use super::*;
use std::{
    io::Write,
    os::unix::fs::PermissionsExt,
    time::{Instant, SystemTime, UNIX_EPOCH},
};

// This process runs *inside* the PID namespace. Waiting on bubblewrap from
// the host measures its monitor and loses the Wine process tree.
#[derive(Debug, Serialize, Deserialize)]
struct Usage {
    wall_s: f64,
    user_s: f64,
    sys_s: f64,
    peak_rss_kib: i64,
}
pub fn supervise() -> Result<()> {
    // SAFETY: subreaper status only affects this single-purpose subprocess.
    ensure!(
        unsafe { libc::prctl(libc::PR_SET_CHILD_SUBREAPER, 1, 0, 0, 0) } == 0,
        "subreaper unavailable"
    );
    let mut args = std::env::args_os().skip(2);
    let receipt = args.next().context("missing receipt path")?;
    let mut cmd = Command::new(args.next().context("missing launch path")?);
    cmd.args(args);
    let start = Instant::now();
    let status = cmd.status()?;
    let wall_s = start.elapsed().as_secs_f64();
    // Wine helpers can double fork. Adopt them and wait for registry flush
    // and server shutdown outside the wall timer.
    loop {
        // SAFETY: this process has no unrelated children. No output pointer is required.
        if unsafe { libc::waitpid(-1, std::ptr::null_mut(), 0) } >= 0 {
            continue;
        }
        let err = std::io::Error::last_os_error();
        if err.raw_os_error() == Some(libc::ECHILD) {
            break;
        }
        if err.kind() != std::io::ErrorKind::Interrupted {
            return Err(err.into());
        }
    }
    let mut usage = std::mem::MaybeUninit::uninit();
    // SAFETY: getrusage fills the output on success.
    ensure!(
        unsafe { libc::getrusage(libc::RUSAGE_CHILDREN, usage.as_mut_ptr()) } == 0,
        "getrusage failed"
    );
    let u = unsafe { usage.assume_init() };
    let secs = |v: libc::timeval| v.tv_sec as f64 + v.tv_usec as f64 / 1e6;
    let usage = Usage {
        wall_s,
        user_s: secs(u.ru_utime),
        sys_s: secs(u.ru_stime),
        peak_rss_kib: u.ru_maxrss,
    };
    fs::write(receipt, serde_json::to_vec(&usage)?)?;
    std::process::exit(status.code().unwrap_or(125))
}

pub(crate) fn now() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap()
        .as_secs()
}
fn copy_tree(from: &Path, to: &Path) -> Result<()> {
    fs::create_dir_all(to)?;
    output(
        Command::new("cp")
            .args(["-a", "--reflink=auto"])
            .arg(from.join("."))
            .arg(to),
    )?;
    Ok(())
}
fn script(p: PathBuf, body: &str) -> Result<()> {
    fs::write(&p, format!("#!/bin/sh\n{body}\n"))?;
    fs::set_permissions(p, fs::Permissions::from_mode(0o755))?;
    Ok(())
}
fn prepare(lab: &Lab, base: &Path, native: bool, game: bool) -> Result<()> {
    fs::copy(std::env::current_exe()?, base.join("supervisor"))?;
    let sys = base.join("sys");
    copy_tree(&lab.sys, &sys)?;
    if lab.build.qemu_sha256.is_some() {
        fs::rename(
            sys.join("usr/bin/wineserver"),
            sys.join("usr/bin/wineserver.arm"),
        )?;
        script(
            sys.join("usr/bin/wineserver"),
            r#"exec "$QEMU" -L "$SYS" "$SYS/usr/bin/wineserver.arm" "$@""#,
        )?;
        script(
            sys.join("usr/lib/wine/aarch64-unix/wine-preloader"),
            r#"exec "$QEMU" -L "$SYS" -E WINELOADERNOEXEC=1 "$@""#,
        )?;
        script(
            base.join("launch"),
            r#"exec "$QEMU" -L "$SYS" "$SYS/usr/bin/wine" "$@""#,
        )?;
    } else {
        let pre = sys.join("usr/lib/wine/aarch64-unix/wine-preloader");
        if pre.with_extension("arm64").exists() {
            fs::rename(pre.with_extension("arm64"), pre)?;
        }
        script(base.join("launch"), r#"exec "$SYS/usr/bin/wine" "$@""#)?;
    }
    ensure!(
        hash(sys.join("usr/bin/wine"))? == lab.build.wine_sha256
            && hash(sys.join("usr/lib/wine/aarch64-windows/ntdll.dll"))? == lab.build.ntdll_sha256,
        "Wine changed"
    );
    for arm in [false, true].into_iter().filter(|arm| !arm || native) {
        for w in ["micro", "cpu"] {
            let exe = compile(lab, base, w, arm)?;
            fs::copy(&exe, base.join(exe.file_name().unwrap()))?;
        }
    }
    if native && game {
        fs::copy(native_game(lab)?, base.join("openttd-arm64.exe"))?;
    }
    Ok(())
}

fn check_pe(lab: &Lab, exe: &Path, native: bool) -> Result<()> {
    let arch = if native { "ARM64" } else { "AMD64" };
    let headers = output(
        Command::new(lab.repo.join(".toolchain/llvm-mingw/bin/llvm-readobj"))
            .arg("--file-headers")
            .arg(exe),
    )?;
    ensure!(
        headers.contains(&format!("Machine: IMAGE_FILE_MACHINE_{arch} ")),
        "expected {arch} PE: {}",
        exe.display()
    );
    Ok(())
}

pub(crate) fn native_game(lab: &Lab) -> Result<PathBuf> {
    let exe = lab.root.join(".cache/workloads/openttd-arm64/openttd.exe");
    if !exe.exists() {
        output(Command::new("bash").arg("scripts/fetch-openttd-arm64.sh"))?;
    }
    ensure!(hash(&exe)? == OTTD_ARM, "ARM64 OpenTTD mismatch");
    check_pe(lab, &exe, true)?;
    Ok(exe)
}

pub(crate) fn compile(lab: &Lab, base: &Path, w: &str, native: bool) -> Result<PathBuf> {
    let name = if w == "cpu" {
        "bench_suite"
    } else {
        "microbench"
    };
    let arch = if native { "aarch64" } else { "x86_64" };
    let compiler = lab.repo.join(format!(
        ".toolchain/llvm-mingw/bin/{arch}-w64-mingw32-clang"
    ));
    ensure!(
        output(Command::new(&compiler).arg("--version"))?
            .lines()
            .next()
            == Some(&lab.build.compiler),
        "compiler version mismatch"
    );
    let work = lab.root.join(".cache/workloads");
    fs::create_dir_all(&work)?;
    let exe = work.join(workload_file(if native { "native" } else { "hex" }, w));
    let stamp = exe.with_extension("stamp");
    let key = format!(
        "{} {} {}",
        lab.build.compiler,
        hash(format!("workloads/{name}.c"))?,
        digest(include_bytes!("runner.rs"))
    );
    if exe.is_file() && fs::read_to_string(&stamp).ok() == Some(format!("{key} {}", hash(&exe)?)) {
        check_pe(lab, &exe, native)?;
        return Ok(exe);
    }
    output(
        Command::new(compiler)
            .env("TMPDIR", base)
            .args([
                "-O2",
                "-nostdlib",
                "-Wl,-e,entry,--no-insert-timestamp",
                &format!("workloads/{name}.c"),
                "-lkernel32",
                "-o",
            ])
            .arg(&exe),
    )?;
    check_pe(lab, &exe, native)?;
    fs::write(stamp, format!("{key} {}", hash(&exe)?))?;
    Ok(exe)
}
pub(crate) fn verify(log: &str, e: &str, w: &str) -> Result<String> {
    let expected = match w {
        "micro" => "microbench.exe",
        "cpu" => "bench_suite.exe",
        _ => "openttd.exe",
    };
    let mut loaded = false;
    let mut seen = std::collections::BTreeSet::new();
    for line in log
        .lines()
        .map(str::to_ascii_lowercase)
        .filter(|s| s.contains(":trace:loaddll:") && s.contains(" loaded "))
    {
        if let Some(name) = line
            .split('"')
            .nth(1)
            .and_then(|s| s.rsplit(['\\', '/']).next())
        {
            loaded |= name == expected;
            if name == "hex.dll"
                || name.contains("arm64ec")
                || name.contains("box64")
                || name.contains("fex.dll")
                || name == "xtajit64.dll"
            {
                seen.insert(name.to_owned());
            }
        }
    }
    if e == "native" {
        ensure!(
            loaded && seen.is_empty(),
            "expected {expected} without translation, saw {seen:?}"
        );
        return Ok(NATIVE.into());
    }
    ensure!(
        loaded && seen.len() == 1 && seen.contains(dll(e)),
        "expected {expected} with {} alone, saw {seen:?}",
        dll(e)
    );
    Ok(dll(e).into())
}
pub(crate) fn shuffle(v: &mut [String], state: &mut u64) {
    // SplitMix64 plus Fisher-Yates. Seed zero is valid.
    for i in (1..v.len()).rev() {
        *state = state.wrapping_add(0x9e3779b97f4a7c15);
        let mut x = *state;
        x = (x ^ (x >> 30)).wrapping_mul(0xbf58476d1ce4e5b9);
        x = (x ^ (x >> 27)).wrapping_mul(0x94d049bb133111eb);
        v.swap(i, ((x ^ (x >> 31)) % ((i + 1) as u64)) as usize);
    }
}
struct Lane<'a> {
    lab: &'a Lab,
    base: &'a Path,
    dir: PathBuf,
    e: &'a str,
    sha: Option<&'a str>,
    timeout: u32,
    hex_env: &'a BTreeMap<String, String>,
}
impl Lane<'_> {
    fn drive(&self) -> PathBuf {
        self.dir.join("prefix/drive_c")
    }
    fn init(&self, ttd: bool) -> Result<()> {
        if self.dir.exists() {
            fs::remove_dir_all(&self.dir)?;
        }
        for sub in ["home", "tmp", "prefix/drive_c/windows/system32"] {
            fs::create_dir_all(self.dir.join(sub))?;
        }
        if self.e != "native" {
            fs::copy(
                self.base.join(dll(self.e)),
                self.drive().join("windows/system32").join(dll(self.e)),
            )?;
        }
        for w in ["micro", "cpu"] {
            fs::copy(
                self.base.join(workload_file(self.e, w)),
                self.drive().join(workload_file("hex", w)),
            )?;
        }
        if ttd {
            copy_tree(
                &self.lab.repo.join(".cache/openttd"),
                &self.drive().join("ttd"),
            )?;
            if self.e == "native" {
                fs::copy(
                    self.base.join("openttd-arm64.exe"),
                    self.drive().join("ttd/openttd.exe"),
                )?;
            }
            if self.base.join("busy-network.sav").exists() {
                fs::copy(
                    self.base.join("busy-network.sav"),
                    self.drive().join("ttd/busy-network.sav"),
                )?;
                copy_tree(
                    Path::new("fixtures/openttd/idle"),
                    &self.drive().join("ttd/ai/idle"),
                )?;
            }
            fs::copy(
                "workloads/openttd.cfg",
                self.drive().join("ttd/openttd.cfg"),
            )?;
        }
        Ok(())
    }
    fn measure(&self, s: &mut Sample, probe: bool, exe_sha: &str, workload: &str) -> Result<()> {
        let drive = self.drive();
        let save_path = drive.join("ttd/save/autosave/exit.sav");
        let busy = workload.starts_with("openttd-");
        let cpu = workload == "cpu";
        let bin = if cpu {
            "bench_suite.exe"
        } else {
            "microbench.exe"
        };
        let mut args = vec![format!(r"C:\{bin}")];
        let mut exe = drive.join(bin);
        if let Some(t) = s.ticks {
            if save_path.exists() {
                fs::remove_file(&save_path)?;
            }
            exe = drive.join("ttd/openttd.exe");
            ensure!(
                hash(drive.join("ttd/openttd.cfg"))? == self.lab.build.config_sha256,
                "config drift"
            );
            args = [
                r"C:\ttd\openttd.exe",
                "-c",
                r"C:\ttd\openttd.cfg",
                "-x",
                "-v",
                &format!("null:ticks={t}"),
                "-s",
                "null",
                "-m",
                "null",
                "-b",
                "32bpp-simple",
                "-G",
                "12345",
                "-g",
            ]
            .map(String::from)
            .to_vec();
            if busy {
                ensure!(
                    hash(drive.join("ttd/busy-network.sav"))? == save::BUSY,
                    "fixture changed"
                );
                args.truncate(args.len() - 3);
                args.extend(["-g".into(), r"C:\ttd\busy-network.sav".into()]);
            }
        }
        ensure!(hash(exe)? == exe_sha, "workload hash mismatch");
        let check_dll = || -> Result<()> {
            if self.e != "native" {
                let installed = drive.join("windows/system32").join(dll(self.e));
                ensure!(
                    hash(installed)? == self.sha.context("missing emulator")?,
                    "emulator hash mismatch"
                );
            }
            Ok(())
        };
        check_dll()?;
        let out = self.dir.join("stdout");
        let err = self.dir.join(if probe && self.e != "native" {
            "probe.log".into()
        } else if probe {
            format!("probe-{workload}-{}.log", s.ticks.unwrap_or_default())
        } else {
            "stderr".into()
        });
        let mut c = Command::new("timeout");
        c.env_clear()
            .env("PATH", "/usr/bin:/bin")
            .env("LANG", "C")
            .env("TZ", "UTC")
            .env("HOME", self.dir.join("home"))
            .env("WINEPREFIX", self.dir.join("prefix"))
            .env("SYS", self.base.join("sys"))
            .env("QEMU", &self.lab.qemu)
            .env(
                "WINEDLLOVERRIDES",
                "mscoree,mshtml,winemenubuilder.exe,winedbg.exe=",
            )
            .env("WINEDEBUG", if probe { "+loaddll" } else { "-all" })
            .args([
                "--kill-after=5",
                &self.timeout.to_string(),
                "bwrap",
                "--die-with-parent",
                "--unshare-pid",
                "--ro-bind",
                "/",
                "/",
                "--bind",
            ])
            .arg(&self.dir)
            .arg(&self.dir)
            .arg("--bind")
            .arg(self.dir.join("tmp"))
            .args(["/tmp", "--dev", "/dev", "--proc", "/proc", "--chdir"])
            .arg(&drive);
        if self.e != "native" {
            c.env("HODLL64", dll(self.e));
        }
        // The sandbox clears the parent environment. Forward only RUNE's
        // explicit controls and check the DLL's effective settings below.
        const SETTINGS: [(&str, &str); 12] = [
            ("HEX_V2_HOT", "hot"),
            ("HEX_V2_CHAIN", "chain"),
            ("HEX_V2_INLINE_IBC", "ibc"),
            ("HEX_V2_DEADFLAGS", "deadflags"),
            ("HEX_V2_TRACE", "trace"),
            ("HEX_CHARM_CHAIN", "chain"),
            ("HEX_CHARM_IBC", "ibc"),
            ("HEX_CHARM_REGPIN", "regpin"),
            ("HEX_CHARM_DEADFLAGS", "deadflags"),
            ("HEX_CHARM_TRACE", "trace"),
            ("HEX_CODE_CACHE_MB", "cache_mb"),
            ("HEX_PROFILE", "profile"),
        ];
        let mut expected = Vec::new();
        if self.e == "hex" {
            if self.base.join("busy-network.sav").exists() {
                c.env("HEX_ENGINE", "v2");
                expected.push(("engine", 2));
            } else if let Ok(engine) = std::env::var("HEX_ENGINE") {
                let id = match engine.as_str() {
                    "stage2" => 0,
                    "stage3a" => 1,
                    "v2" => 2,
                    _ => bail!("unknown HEX_ENGINE"),
                };
                c.env("HEX_ENGINE", engine);
                expected.push(("engine", id));
            }
            if !self.base.join("busy-network.sav").exists() {
                for (name, counter) in SETTINGS {
                    if !self.hex_env.contains_key(name)
                        && let Ok(value) = std::env::var(name)
                    {
                        expected.push((counter, value.parse::<u64>()?));
                        c.env(name, value);
                    }
                }
                if let Some(path) = std::env::var_os("HEX_GRIMOIRE") {
                    c.env("HEX_GRIMOIRE", path);
                }
            }
            for (k, v) in self.hex_env {
                c.env(k, v);
                if let Some((_, counter)) = SETTINGS.iter().find(|(name, _)| name == &k.as_str())
                    && let Ok(n) = v.parse::<u64>()
                {
                    expected.push((counter, n));
                }
            }
        }
        if self.lab.build.qemu_sha256.is_some() {
            c.env("FEX_TSOENABLED", "0")
                .env("FEX_VECTORTSOENABLED", "0")
                .env("FEX_MEMCPYSETTSOENABLED", "0");
        }
        let receipt = self.dir.join("usage.json");
        if receipt.exists() {
            fs::remove_file(&receipt)?;
        }
        c.arg(self.base.join("supervisor"))
            .arg("__supervise")
            .arg(&receipt)
            .arg(self.base.join("launch"))
            .args(args)
            .stdin(std::process::Stdio::null())
            .stdout(fs::File::create(&out)?)
            .stderr(fs::File::create(&err)?);
        let start = Instant::now();
        let status = c.status()?;
        s.wall_s = start.elapsed().as_secs_f64();
        s.exit_code = status.code();
        if receipt.is_file() {
            let usage: Usage = serde_json::from_slice(&fs::read(receipt)?)?;
            s.wall_s = usage.wall_s;
            s.user_s = usage.user_s;
            s.sys_s = usage.sys_s;
            s.peak_rss_kib = usage.peak_rss_kib;
        } else if status.success() {
            bail!("missing child usage receipt")
        }
        let log = String::from_utf8_lossy(&fs::read(err)?).into_owned();
        for line in log.lines().filter(|l| l.starts_with("[HEX] ")) {
            for item in line.split_whitespace() {
                if let Some((k, v)) = item.split_once('=')
                    && let Ok(n) = v.parse()
                {
                    s.hex_counters.insert(k.into(), n);
                }
            }
        }
        if !status.success() {
            bail!(
                "{status} {} {}",
                if s.exit_code == Some(124) {
                    "timeout"
                } else {
                    ""
                },
                log.lines()
                    .last()
                    .unwrap_or_default()
                    .chars()
                    .take(200)
                    .collect::<String>()
            );
        }
        ensure!(
            s.user_s + s.sys_s > 0. && s.peak_rss_kib > 0,
            "missing child resource measurements"
        );
        check_dll()?;
        for (key, value) in expected {
            ensure!(
                s.hex_counters.get(key) == Some(&value),
                "HEX did not confirm {key}={value}"
            );
        }
        if self.e == "hex" && workload == "openttd" && std::env::var_os("HEX_GRIMOIRE").is_some() {
            ensure!(
                s.hex_counters.get("grimoire_hits").is_some_and(|n| *n > 0),
                "no HEXPACK hits"
            );
        }
        if probe {
            verify(&log, self.e, workload)?;
            s.load_trace_sha256 = Some(digest(log.as_bytes()));
        }
        if let Some(t) = s.ticks {
            let bytes = fs::read(save_path).context("missing exit.sav")?;
            s.save_sha256 = Some(digest(&bytes));
            s.save = Some(save::parse(&bytes)?);
            if busy {
                return save::check_busy(s, t);
            }
            save::validate(s.save.as_ref().unwrap(), t)?;
            if self.e == "hex" && std::env::var("HEX_ENGINE").as_deref() == Ok("v2") && t == 100 {
                // OpenTTD 16.0, seed 12345, uncompressed exit save. Only
                // the random ASCII DATE.id may differ from the Stage 2 replay.
                ensure!(
                    bytes.len() == 88976 && bytes[50192..50224].iter().all(u8::is_ascii_hexdigit),
                    "unexpected DATE.id layout"
                );
                let normalised = digest(&[&bytes[..50192], &bytes[50224..]].concat());
                ensure!(
                    normalised
                        == "2de427649a0414d6a3482177549284688637fccb72c69715cc7996578afbc5ea",
                    "save differs outside DATE.id"
                );
                s.hex_counters.insert("save_matches_stage2".into(), 1);
            }
        } else {
            s.checksum = Some(fs::read_to_string(out)?.trim().into());
            ensure!(
                s.checksum.as_deref() == Some(if cpu { CPU_SUM } else { CHECKSUM }),
                "{workload} checksum mismatch"
            );
        }
        Ok(())
    }
}
pub fn run(lab: Lab, r: Run) -> Result<()> {
    ensure!(
        !r.label.is_empty()
            && r.label
                .bytes()
                .all(|b| b.is_ascii_alphanumeric() || b"_-.".contains(&b)),
        "invalid label"
    );
    ensure!(
        r.engines
            .iter()
            .collect::<std::collections::HashSet<_>>()
            .len()
            == r.engines.len(),
        "duplicate engines"
    );
    let hex_env = r.parsed_hex_env()?;
    fs::create_dir_all("results")?;
    let mut file =
        fs::File::create_new(format!("results/{}.jsonl", r.label)).context("use a fresh label")?;
    let base = lab
        .root
        .join(format!(".cache/runs/{}-{}", r.label, std::process::id()));
    fs::create_dir_all(&base)?;
    prepare(&lab, &base, r.engines.contains(&Engine::Native), true)?;
    let names = r.engine_names();
    let micro = |e: &str| hash(base.join(workload_file(e, "micro")));
    let has = |w: &str| r.suite.iter().any(|s| s == "full" || s == w);
    let mut engines = BTreeMap::new();
    for e in &names {
        let mut sha = None;
        let probe = (|| -> Result<()> {
            if e != "native" {
                let (src, h) = lab.engine(e)?;
                sha = Some(h);
                fs::copy(src, base.join(dll(e)))?;
            }
            let lane = Lane {
                lab: &lab,
                base: &base,
                dir: base.join(e),
                e,
                sha: sha.as_deref(),
                timeout: r.timeout,
                hex_env: &hex_env,
            };
            lane.init(has("openttd"))?;
            lane.measure(&mut Sample::default(), true, &micro(e)?, "micro")?;
            if e == "native" && has("openttd") {
                lane.measure(
                    &mut Sample {
                        ticks: Some(10),
                        ..Default::default()
                    },
                    true,
                    OTTD_ARM,
                    "openttd",
                )?;
            }
            Ok(())
        })()
        .err()
        .map(|err| format!("probe {err:#}"));
        match &probe {
            Some(reason) => eprintln!("{e} FAIL · {reason}"),
            None => eprintln!("{e} probe PASS · {}", sha.as_deref().unwrap_or(NATIVE)),
        }
        engines.insert(e.clone(), (sha, probe));
    }
    let mut state = r.seed;
    let mut failed = 0;
    for w in ["openttd", "micro"].into_iter().filter(|w| has(w)) {
        let n = if w == "micro" {
            r.micro_iterations
                .unwrap_or(if has("openttd") && r.iterations == 3 {
                    10
                } else {
                    r.iterations
                })
        } else {
            r.iterations
        };
        for iteration in 1..=n {
            let mut order = names.clone();
            shuffle(&mut order, &mut state);
            for (position, e) in order.iter().enumerate() {
                let (sha, error) = &engines[e];
                for cache in if r.cold_and_warm {
                    vec!["cold", "warm"]
                } else {
                    vec!["warm"]
                } {
                    let mut row = Row {
                        schema: 1,
                        ticks_100_only: r.ticks_100_only && w == "openttd",
                        label: r.label.clone(),
                        unix_s: now(),
                        build: lab.build.clone(),
                        engine: e.clone(),
                        hex_env: if matches!(e.as_str(), "hex" | "hex-v2") {
                            hex_env.clone()
                        } else {
                            BTreeMap::new()
                        },
                        dll_sha256: sha.clone(),
                        workload: w.into(),
                        exe_sha256: if w == "micro" {
                            micro(e)?
                        } else {
                            openttd_hash(e).into()
                        },
                        iteration,
                        position,
                        seed: r.seed,
                        cache: cache.into(),
                        probe: error.is_none().then(|| probe_name(e).into()),
                        samples: vec![],
                        startup_s: None,
                        ticks_per_s: None,
                        failure: error.clone(),
                    };
                    if error.is_none() {
                        let lane = Lane {
                            lab: &lab,
                            base: &base,
                            dir: if cache == "cold" {
                                base.join(format!("{e}-cold"))
                            } else {
                                base.join(e)
                            },
                            e,
                            sha: sha.as_deref(),
                            timeout: r.timeout,
                            hex_env: &hex_env,
                        };
                        for ticks in if w == "micro" {
                            vec![None]
                        } else if row.ticks_100_only {
                            vec![Some(100)]
                        } else {
                            vec![Some(10), Some(100)]
                        } {
                            let mut s = Sample {
                                ticks,
                                ..Default::default()
                            };
                            let result = (|| -> Result<()> {
                                if cache == "cold" {
                                    lane.init(w == "openttd")?;
                                }
                                lane.measure(&mut s, false, &row.exe_sha256, w)
                            })();
                            if let Err(err) = result {
                                s.failure = Some(format!("{err:#}"));
                                row.failure = s.failure.clone();
                            }
                            eprintln!(
                                "{w} {iteration}/{n} {cache} {e} {} {:.4}s {}",
                                ticks.map_or_else(String::new, |n| format!("{n} ticks")),
                                s.wall_s,
                                s.failure.as_deref().unwrap_or("PASS")
                            );
                            row.samples.push(s);
                        }
                        if w == "openttd" && !row.ticks_100_only && row.failure.is_none() {
                            let short = row.samples[0].wall_s;
                            let slope = (row.samples[1].wall_s - short) / 90.;
                            if slope > 0. && short >= slope * 10. {
                                row.startup_s = Some(short - slope * 10.);
                                row.ticks_per_s = Some(1. / slope);
                            }
                        }
                    }
                    if row.failure.is_some() {
                        failed += 1;
                    }
                    serde_json::to_writer(&mut file, &row)?;
                    writeln!(file)?;
                    file.flush()?;
                }
            }
        }
    }
    drop(file);
    report::summary(&format!("results/{}.jsonl", r.label))?;
    ensure!(failed == 0, "{failed} failed rows retained");
    Ok(())
}

pub struct Host {
    lab: Lab,
    base: PathBuf,
    hashes: BTreeMap<String, String>,
}
impl Host {
    pub fn new(lab: Lab, r: &Run) -> Result<Self> {
        let base = lab
            .root
            .join(format!(".cache/runs/{}-{}", r.label, std::process::id()));
        fs::create_dir_all(&base)?;
        let mut hashes = BTreeMap::new();
        let native = r.engines.contains(&Engine::Native);
        let game = experiment::workloads(r)
            .iter()
            .any(|w| w.starts_with("openttd-"));
        prepare(&lab, &base, native, game)?;
        for e in ["hex", "native"]
            .into_iter()
            .filter(|e| *e != "native" || native)
        {
            for w in ["micro", "cpu"] {
                let file = workload_file(e, w);
                hashes.insert(file.into(), hash(base.join(file))?);
            }
            hashes.insert(workload_file(e, "openttd").into(), openttd_hash(e).into());
        }
        fs::copy(
            "fixtures/openttd/busy-network.sav",
            base.join("busy-network.sav"),
        )?;
        for e in &r.engine_names() {
            if e == "native" {
                continue;
            }
            match lab.engine(e) {
                Ok((p, h)) => {
                    fs::copy(p, base.join(dll(e)))?;
                    hashes.insert(e.clone(), h);
                }
                Err(err) => eprintln!("{e} unavailable: {err:#}"),
            }
        }
        Ok(Self { lab, base, hashes })
    }
}
impl experiment::Backend for Host {
    fn build(&self) -> &Build {
        &self.lab.build
    }
    fn hash(&self, key: &str) -> Option<String> {
        self.hashes.get(key).cloned()
    }
    fn launch(
        &self,
        r: &Run,
        e: &str,
        cache: &str,
        w: &str,
        s: &mut Sample,
        probe: bool,
    ) -> Result<()> {
        let hex_env = r.parsed_hex_env()?;
        let sha = self.hashes.get(e).map(String::as_str);
        let lane = Lane {
            lab: &self.lab,
            base: &self.base,
            dir: self.base.join(format!("{e}-{cache}")),
            e,
            sha,
            timeout: r.timeout,
            hex_env: &hex_env,
        };
        if (probe && w == "micro") || cache == "cold" {
            lane.init(
                experiment::workloads(r)
                    .iter()
                    .any(|w| w.starts_with("openttd-")),
            )?;
        }
        lane.measure(s, probe, self.hashes[workload_file(e, w)].as_str(), w)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn load_probe_requires_exact_candidate_and_no_competitor() {
        let hex = r#"0024:trace:loaddll:build_module Loaded L"C:\\windows\\system32\\hex.dll" at 00: native"#;
        let fex = r#"0024:trace:loaddll:build_module Loaded L"C:\\windows\\system32\\libarm64ecfex.dll" at 00: builtin"#;
        assert!(verify(hex, "hex", "micro").is_err());
        let trace = format!("{hex}\n{}", hex.replace("hex.dll", "microbench.exe"));
        assert_eq!(verify(&trace, "hex", "micro").unwrap(), "hex.dll");
        assert!(verify(&trace, "hex", "cpu").is_err());
        assert!(verify(&format!("{trace}\n{fex}"), "hex", "micro").is_err());
        assert!(verify(fex, "hex", "micro").is_err());
        assert!(verify(&format!("{hex}\n{fex}"), "fex", "micro").is_err());
        assert!(verify("could not load hex.dll", "hex", "micro").is_err());
        assert!(verify(&hex.replace("hex.dll", "nothex.dll"), "hex", "micro").is_err());
    }

    #[test]
    fn native_requires_actual_workload_and_no_translator() {
        let trace = |name: &str| {
            format!(r#"0024:trace:loaddll:build_module Loaded L"C:\\{name}" at 0000: native"#)
        };
        let good = trace("microbench.exe");
        assert_eq!(verify(&good, "native", "micro").unwrap(), NATIVE);
        assert!(verify("", "native", "micro").is_err());
        assert!(verify(&good, "native", "cpu").is_err());
        for dll in [
            "HEX.DLL",
            "libarm64ecfex.dll",
            "libarm64ecbox64.dll",
            "box64ec.dll",
            "xtajit64.dll",
        ] {
            assert!(
                verify(&format!("{good}\n{}", trace(dll)), "native", "micro").is_err(),
                "{dll}"
            );
        }
    }
    #[test]
    fn native_is_first_class_and_default() {
        for args in [
            vec!["tw", "run"],
            vec!["tw", "run", "--engines", "native,hex,fex,box64ec"],
        ] {
            let Action::Run(run) = Cli::try_parse_from(args).unwrap().command else {
                panic!()
            };
            assert_eq!(run.engines[0], Engine::Native);
            assert_eq!(run.engine_names(), ENGINES);
        }
    }
    #[test]
    fn seeded_order_repeats_and_varies() {
        fn seq(mut seed: u64) -> Vec<Vec<String>> {
            (0..10)
                .map(|_| {
                    let mut engines = ENGINES.map(str::to_string).to_vec();
                    shuffle(&mut engines, &mut seed);
                    engines
                })
                .collect()
        }
        assert_eq!(seq(0), seq(0));
        assert_ne!(seq(0), seq(123));
        assert!(seq(12345).windows(2).any(|w| w[0] != w[1]));
    }
}
