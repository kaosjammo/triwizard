use super::*;
use crate::{
    experiment::Backend,
    telemetry::{self, Gate, Reading},
};
use std::{
    cell::RefCell,
    collections::BTreeSet,
    os::unix::fs::{MetadataExt, symlink},
    process::Stdio,
    sync::Mutex,
    time::{Duration, Instant},
};

const ROOT: &str = "/data/local/tmp/triwizard";
const SCRIPT: &str = include_str!("../scripts/android-device-runner.sh");
const STAGE2: &str = "227f730d69d6a5e7136abc3d8f9c2f49244a80ceff8cb81f5db68efb5ba3d72a";
const GUARD: &str = r#"set -eu
umask 077
[ "$(id -u)" = 2000 ] || exit 70
cd /data/local/tmp
[ ! -L triwizard ] || exit 71
if [ -e triwizard ]; then
    [ -d triwizard ] && [ ! -L triwizard/.owner ] && [ "$(cat triwizard/.owner)" = triwizard-lab-v1 ] || exit 72
fi
"#;

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Device {
    #[serde(skip_serializing, default)]
    serial: String,
    device_id: String,
    transport: String,
    abi: String,
    model: String,
    manufacturer: String,
    soc: String,
    platform: String,
    hardware: String,
    android: String,
    kernel: String,
    machine: String,
    features: Vec<String>,
    free_kib: Option<u64>,
    manifest: Option<String>,
    telemetry: Reading,
}
fn slugify(raw: &str) -> String {
    raw.chars()
        .map(|c| {
            if c.is_ascii_alphanumeric() {
                c.to_ascii_lowercase()
            } else {
                '-'
            }
        })
        .collect::<String>()
        .split('-')
        .filter(|s| !s.is_empty())
        .collect::<Vec<_>>()
        .join("-")
}
fn device_slug(model: &str, soc: &str, serial: &str) -> String {
    if model.eq_ignore_ascii_case("SM-F956B") {
        return "galaxy-z-fold6".into();
    }
    let model_slug = slugify(model);
    if !model_slug.is_empty() {
        return model_slug;
    }
    let soc_slug = slugify(soc);
    if !soc_slug.is_empty() {
        return format!("android-{soc_slug}");
    }
    format!("android-{}", &digest(serial.as_bytes())[..8])
}
fn disambiguate_device_ids(devices: &mut [Device]) {
    let mut counts: BTreeMap<String, usize> = BTreeMap::new();
    for d in devices.iter() {
        *counts.entry(d.device_id.clone()).or_default() += 1;
    }
    let mut seen: BTreeMap<String, usize> = BTreeMap::new();
    for d in devices.iter_mut() {
        if counts.get(&d.device_id).copied().unwrap_or(0) > 1 {
            let n = seen.entry(d.device_id.clone()).or_default();
            *n += 1;
            d.device_id = format!("{}-{n}", d.device_id);
        }
    }
}
fn attached(raw: &str) -> Vec<&str> {
    raw.lines()
        .filter_map(|line| {
            let mut it = line.split_whitespace();
            let id = it.next()?;
            (it.next() == Some("device")
                && !id.starts_with('-')
                && id
                    .bytes()
                    .all(|b| b.is_ascii_alphanumeric() || b".:_-[]".contains(&b)))
            .then_some(id)
        })
        .collect()
}
fn parse_device(id: &str, raw: &str) -> Device {
    let props: BTreeMap<_, _> = raw.lines().filter_map(|l| l.split_once('=')).collect();
    let get = |k: &str| props.get(k).copied().unwrap_or_default().to_string();
    let mut features = raw
        .lines()
        .filter(|l| l.starts_with("Features"))
        .filter_map(|s| s.split_once(':'))
        .map(|(_, s)| s.split_whitespace().collect::<BTreeSet<_>>());
    let common = features
        .next()
        .map(|first| features.fold(first, |a, b| a.intersection(&b).copied().collect()))
        .unwrap_or_default();
    let model = get("ro.product.model");
    let soc = get("ro.soc.model");
    Device {
        serial: id.into(),
        device_id: device_slug(&model, &soc, id),
        transport: if id.contains(':') || id.contains("_adb-tls-") {
            "wifi"
        } else if id.starts_with("emulator-") {
            "emulator"
        } else {
            "usb"
        }
        .into(),
        abi: get("ro.product.cpu.abi"),
        model,
        manufacturer: get("ro.product.manufacturer"),
        soc,
        platform: get("ro.board.platform"),
        hardware: get("ro.hardware"),
        android: get("ro.build.version.release"),
        kernel: get("kernel"),
        machine: get("machine"),
        features: common.into_iter().map(String::from).collect(),
        free_kib: get("free_kib").parse().ok(),
        manifest: props.get("manifest").map(|s| s.to_string()),
        telemetry: telemetry::parse(raw),
    }
}
fn adb(id: &str) -> Command {
    let mut cmd = Command::new("adb");
    cmd.args(["-s", id]);
    cmd
}
fn shell(id: &str, script: &str) -> Result<String> {
    let o = adb(id).args(["shell", "-T", script]).output()?;
    ensure!(
        o.status.success(),
        "adb {} {} {}",
        o.status,
        String::from_utf8_lossy(&o.stderr).replace(id, "<device>"),
        String::from_utf8_lossy(&o.stdout).replace(id, "<device>")
    );
    Ok(String::from_utf8(o.stdout)?.replace("\r\n", "\n"))
}
fn select(target: Option<&str>, all: bool) -> Result<Vec<Device>> {
    let listed = output(Command::new("adb").args(["devices", "-l"]))?;
    let ids = attached(&listed);
    let exact_serial = target.is_some_and(|t| t != "all" && ids.contains(&t));
    let mut devices = vec![];
    for id in ids {
        if exact_serial && target != Some(id) {
            continue;
        }
        let d = parse_device(id, &shell(id, &format!("set -- info\n{SCRIPT}"))?);
        if all || (d.abi == "arm64-v8a" && d.machine == "aarch64" && d.transport != "emulator") {
            devices.push(d);
        }
    }
    disambiguate_device_ids(&mut devices);
    if let Some(t) = target
        && t != "all"
    {
        devices.retain(|d| d.serial == t || d.device_id == t);
    }
    ensure!(
        target.is_none() || !devices.is_empty(),
        "no authorised ARM64 device matched {target:?}"
    );
    Ok(devices)
}
pub fn devices(all: bool, json: bool) -> Result<()> {
    let ds = select(None, all)?;
    if json {
        println!("{}", serde_json::to_string_pretty(&ds)?);
    } else {
        for d in ds {
            println!(
                "{} {} {} {} {} {} Android {} {}\n  {}\n  {} KiB free · manifest {}\n  {}",
                d.device_id,
                d.transport,
                d.abi,
                d.manufacturer,
                d.model,
                d.soc,
                d.android,
                d.kernel,
                d.features.join(" "),
                d.free_kib.unwrap_or(0),
                d.manifest.as_deref().unwrap_or("absent"),
                serde_json::to_string(&d.telemetry)?
            );
        }
    }
    Ok(())
}
pub fn clean(target: &str) -> Result<()> {
    for d in select(Some(target), false)? {
        shell(
            &d.serial,
            &format!(
                "{GUARD}\n[ ! -e triwizard/.lock ] || exit 73\nrm -rf /data/local/tmp/triwizard\n[ ! -e triwizard ] && [ ! -L triwizard ]"
            ),
        )?;
        println!("{} removed and checked {ROOT}", d.device_id);
    }
    Ok(())
}

type Manifest = BTreeMap<String, String>;
fn manifest_text(m: &Manifest) -> String {
    m.iter().map(|(p, h)| format!("{h}  {p}\n")).collect()
}
fn read_manifest(raw: &str) -> Result<Manifest> {
    let mut m = Manifest::new();
    for l in raw.lines() {
        let (h, p) = l.split_once("  ").context("bad manifest")?;
        ensure!(
            h.len() == 64
                && h.bytes().all(|c| c.is_ascii_hexdigit())
                && safe(p)
                && m.insert(p.into(), h.into()).is_none(),
            "unsafe manifest"
        );
    }
    Ok(m)
}
fn safe(path: &str) -> bool {
    (path.starts_with("sys/")
        || path.starts_with("bin/")
        || path.starts_with("engines/")
        || path.starts_with("work/"))
        && path.split('/').all(|p| {
            !matches!(p, "" | "." | "..")
                && p.bytes()
                    .all(|c| c.is_ascii_alphanumeric() || b"._+-".contains(&c))
        })
}
fn changed<'a>(new: &'a Manifest, old: &Manifest) -> Vec<&'a String> {
    new.iter()
        .filter(|(k, v)| old.get(*k) != Some(*v))
        .map(|(k, _)| k)
        .collect()
}
#[derive(Default)]
struct Bundle {
    files: BTreeMap<String, PathBuf>,
    hashes: Manifest,
}
impl Bundle {
    fn add(&mut self, to: &str, from: impl AsRef<Path>) -> Result<()> {
        ensure!(safe(to), "unsafe payload path {to}");
        let path = from.as_ref();
        if path.is_dir() {
            for entry in fs::read_dir(path)? {
                let e = entry?;
                ensure!(
                    !e.file_type()?.is_symlink() || !e.path().is_dir(),
                    "unexpected directory link"
                );
                self.add(
                    &format!("{to}/{}", e.file_name().to_string_lossy()),
                    e.path(),
                )?;
            }
        } else {
            self.files.insert(to.into(), path.canonicalize()?);
        }
        Ok(())
    }
    fn add_executables(
        &mut self,
        mut build: impl FnMut(&str, bool) -> Result<PathBuf>,
    ) -> Result<()> {
        for e in ["hex", "native"] {
            for w in ["micro", "cpu", "openttd"] {
                // The x64 OpenTTD executable comes with the shared data tree.
                if e == "hex" && w == "openttd" {
                    continue;
                }
                self.add(
                    &format!("work/{}", workload_file(e, w)),
                    build(w, e == "native")?,
                )?;
            }
        }
        Ok(())
    }
    fn prepare(lab: &Lab, stage2: bool) -> Result<Self> {
        output(
            Command::new("bash")
                .arg("scripts/fetch-android-tools.sh")
                .arg(&lab.sys),
        )?;
        let mut b = Self::default();
        for path in [
            "usr/bin/wine",
            "usr/bin/wineserver",
            "usr/lib/wine",
            "usr/lib/aarch64-linux-gnu",
            "usr/lib/ld-linux-aarch64.so.1",
            "usr/share/wine",
            "etc",
        ] {
            b.add(&format!("sys/{path}"), lab.sys.join(path))?;
        }
        b.add(
            "sys/usr/lib/wine/aarch64-unix/wine-preloader",
            lab.sys
                .join("usr/lib/wine/aarch64-unix/wine-preloader.arm64"),
        )?;
        for tool in [
            "proot",
            "loader",
            "libtalloc.so.2",
            "libandroid-shmem.so",
            "supervise",
            "libtriwizard_android.so",
        ] {
            b.add(
                &format!("bin/{tool}"),
                format!(".cache/android-tools/bin/{tool}"),
            )?;
        }
        b.add(
            "bin/triwizard-device-run.sh",
            "scripts/android-device-runner.sh",
        )?;
        b.add("bin/wineserver", "scripts/android-wineserver.sh")?;
        for e in TRANSLATORS {
            b.add(engine_path(e), lab.engine(e)?.0)?;
        }
        if stage2 {
            ensure!(
                hash(".cache/hex.dll")? == STAGE2,
                "missing or wrong Stage 2 archive"
            );
            b.add(engine_path("hex-stage2"), ".cache/hex.dll")?;
        }
        b.add_executables(|w, native| {
            if w == "openttd" {
                runner::native_game(lab)
            } else {
                runner::compile(lab, &lab.root.join(".cache"), w, native)
            }
        })?;
        b.add("work/ttd", lab.repo.join(".cache/openttd"))?;
        b.add("work/ttd/openttd.cfg", "workloads/openttd.cfg")?;
        b.add(
            "work/ttd/busy-network.sav",
            "fixtures/openttd/busy-network.sav",
        )?;
        b.add("work/ttd/ai/idle", "fixtures/openttd/idle")?;
        // Cache large unchanged inputs by file identity and nanosecond ctime.
        // Every transferred file is checked again on the device.
        let cache = ".cache/android-tools/hashes.json";
        let old: Manifest =
            serde_json::from_slice(&fs::read(cache).unwrap_or_default()).unwrap_or_default();
        let mut next = Manifest::new();
        for (k, path) in &b.files {
            let m = fs::metadata(path)?;
            let id = format!(
                "{}:{}:{}:{}:{}",
                m.dev(),
                m.ino(),
                m.len(),
                m.ctime(),
                m.ctime_nsec()
            );
            let h = match old.get(&id) {
                Some(v) => v.clone(),
                None => hash(path)?,
            };
            next.insert(id, h.clone());
            b.hashes.insert(k.clone(), h);
        }
        fs::write(cache, serde_json::to_vec(&next)?)?;
        ensure!(
            b.hashes
                .get("work/openttd-arm64/openttd.exe")
                .map(String::as_str)
                == Some(OTTD_ARM)
                && b.hashes.get("work/ttd/openttd.exe").map(String::as_str) == Some(OTTD)
                && b.hashes
                    .get("work/ttd/busy-network.sav")
                    .map(String::as_str)
                    == Some(save::BUSY),
            "workload drift"
        );
        Ok(b)
    }
    fn sync(&self, d: &Device) -> Result<()> {
        let id = &d.serial;
        let label = &d.device_id;
        let old = read_manifest(&shell(
            id,
            &format!(
                "{GUARD}
if [ ! -d triwizard ]; then mkdir triwizard; echo triwizard-lab-v1 > triwizard/.owner; fi
cd triwizard
[ ! -L manifest ] && [ ! -e .lock ] || exit 73
if [ -f manifest ]; then cat manifest; fi"
            ),
        )?)?;
        let delta = changed(&self.hashes, &old);
        let stale: Vec<_> = old
            .keys()
            .filter(|p| !self.hashes.contains_key(*p))
            .collect();
        if delta.is_empty() && stale.is_empty() {
            println!("{label} already current");
            return Ok(());
        }
        let needed = delta.iter().try_fold(0u64, |n, k| {
            fs::metadata(&self.files[*k]).map(|m| n + m.len().div_ceil(1024))
        })?;
        ensure!(
            d.free_kib.is_none_or(|free| free >= needed + 65536),
            "{label} insufficient space for deployment"
        );
        let dir = PathBuf::from(format!(".cache/android-tools/sync-{}", std::process::id()));
        fs::create_dir(&dir)?;
        let result = (|| -> Result<()> {
            let mut updates = Manifest::new();
            for path in &delta {
                let file = dir.join(path);
                fs::create_dir_all(file.parent().unwrap())?;
                symlink(&self.files[*path], file)?;
                updates.insert((*path).clone(), self.hashes[*path].clone());
            }
            fs::write(dir.join("changes"), manifest_text(&updates))?;
            fs::write(dir.join("manifest.new"), manifest_text(&self.hashes))?;
            let mut tar = Command::new("tar")
                .arg("-C")
                .arg(&dir)
                .args(["--hard-dereference", "-chf", "-", "."])
                .stdout(Stdio::piped())
                .spawn()?;
            let remove = stale
                .iter()
                .map(|p| format!("rm -f {p}\n"))
                .collect::<String>();
            let cmd=format!("{GUARD}
cd triwizard
mkdir .lock
trap 'rmdir .lock' EXIT
for p in sys bin engines work changes manifest.new; do
    [ ! -L \"$p\" ] || exit 71
    if [ -d \"$p\" ]; then [ -z \"$(find \"$p\" -type l -print)\" ] || exit 71; fi
done
rm -f manifest
tar -xf -
mkdir -p sys/tmp sys/lib sys/dev sys/proc sys/work
{remove}
if [ -s changes ]; then sha256sum -c changes >/dev/null; fi
chmod 700 bin/* sys/usr/bin/* sys/usr/lib/ld-linux-aarch64.so.1 sys/usr/lib/aarch64-linux-gnu/ld-linux-aarch64.so.1 sys/usr/lib/wine/aarch64-unix/wine*
rm -f changes
mv manifest.new manifest
sha256sum manifest");
            let sync = adb(id)
                .args(["shell", "-T", &cmd])
                .stdin(tar.stdout.take().unwrap())
                .output()?;
            let status = tar.wait()?;
            let h = digest(manifest_text(&self.hashes).as_bytes());
            ensure!(
                status.success() && sync.status.success() && sync.stdout.starts_with(h.as_bytes()),
                "sync failed {} {}",
                sync.status,
                String::from_utf8_lossy(&sync.stderr)
            );
            println!("{label} {} payload files transferred · {h}", delta.len());
            Ok(())
        })();
        fs::remove_dir_all(dir)?;
        result
    }
}
pub fn deploy(lab: Lab, target: &str, stage2: bool) -> Result<()> {
    let devices = select(Some(target), false)?;
    let bundle = Bundle::prepare(&lab, stage2)?;
    let text = manifest_text(&bundle.hashes);
    let key = digest(text.as_bytes());
    fs::write(format!(".cache/android-tools/{key}.manifest"), text)?;
    fs::write(
        format!(".cache/android-tools/{key}.build"),
        serde_json::to_vec(&lab.build)?,
    )?;
    for d in devices {
        bundle.sync(&d)?;
    }
    Ok(())
}
fn engine_path(e: &str) -> &'static str {
    match e {
        "hex-stage2" => "engines/stage2/hex.dll",
        "fex" | "fex-tso0" => "engines/libarm64ecfex.dll",
        "box64ec" => "engines/libarm64ecbox64.dll",
        _ => "engines/hex.dll",
    }
}

fn parse_hex_log(log: &str, s: &mut Sample) {
    for line in log.lines().filter(|l| l.starts_with("[HEX] ")) {
        for item in line.split_whitespace() {
            if let Some((k, v)) = item.split_once('=') {
                if k == "host_arm64_features" && !v.is_empty() {
                    s.host_arm64_features = Some(v.into());
                } else if let Ok(n) = v.parse() {
                    s.hex_counters.insert(k.into(), n);
                }
            }
        }
    }
}

struct Android {
    device: Device,
    build: Build,
    manifest: Manifest,
    modes: RefCell<BTreeMap<String, String>>,
    oracle: Option<RefCell<save::NativeOracle>>,
}
impl Android {
    fn open(device: Device) -> Result<Self> {
        let key = device.manifest.as_deref().context("deploy first")?;
        ensure!(
            key.len() == 64 && key.bytes().all(|c| c.is_ascii_hexdigit()),
            "invalid device digest"
        );
        let raw = fs::read_to_string(format!(".cache/android-tools/{key}.manifest"))
            .context("unknown deployment, deploy from this host first")?;
        ensure!(digest(raw.as_bytes()) == key, "local manifest drift");
        let manifest = read_manifest(&raw)?;
        let mut build: Build =
            serde_json::from_slice(&fs::read(format!(".cache/android-tools/{key}.build"))?)?;
        build.host = device.device_id.clone();
        build.qemu_sha256 = None;
        build.mode = "native-arm64".into();
        ensure!(
            manifest.get("bin/triwizard-device-run.sh") == Some(&digest(SCRIPT.as_bytes())),
            "runner changed, redeploy"
        );
        shell(
            &device.serial,
            &format!(
                "{GUARD}
cd triwizard
mkdir .lock
trap 'rmdir .lock' EXIT
[ ! -L manifest ] && [ \"$(sha256sum manifest | cut -d' ' -f1)\" = {key} ] || exit 74
sha256sum -c manifest >/dev/null
trap - EXIT"
            ),
        )?;
        Ok(Self {
            device,
            build,
            manifest,
            modes: RefCell::new(BTreeMap::new()),
            oracle: None,
        })
    }
    fn attempt(
        &self,
        request: &str,
        mode: &str,
        e: &str,
        w: &str,
        s: &mut Sample,
        probe: bool,
        hex_env: &BTreeMap<String, String>,
    ) -> Result<String> {
        let id = &self.device.serial;
        let env_prefix = if matches!(e, "hex" | "hex-v2") && !hex_env.is_empty() {
            format!("TRIWIZARD_HEX_ENV='{}' ", format_hex_env(hex_env))
        } else {
            String::new()
        };
        let raw = shell(
            id,
            &format!(
                "{GUARD}\ncd triwizard\n{env_prefix}sh bin/triwizard-device-run.sh run {request}"
            ),
        )?;
        let (receipt, data) = raw.split_once('\n').context("missing receipt")?;
        let mut fields = receipt.split_whitespace();
        let time = fields.next().context("missing time")?;
        let code = fields.next().context("missing code")?;
        if let Some(user) = fields.next() {
            s.user_s = user.parse()?;
            s.sys_s = fields.next().context("missing system time")?.parse()?;
        }
        s.wall_s = time.parse()?;
        s.exit_code = Some(code.parse()?);
        let (trace, rest) = data
            .split_once("TW-OUTPUT\n")
            .context("missing output marker")?;
        let (stdout, log) = rest.split_once("TW-LOG\n").context("missing log marker")?;
        let (log, diagnostics) = log.split_once("\nTW-DATA\n").unwrap_or((log, ""));
        let profiling =
            e.ends_with("profile") || request.split_whitespace().nth(7) == Some("profile");
        s.telemetry = trace
            .split("UP ")
            .skip(1)
            .map(|l| telemetry::parse(&format!("UP {l}")))
            .collect();
        s.peak_rss_kib = s
            .telemetry
            .iter()
            .filter_map(|v| v.memory.as_ref().map(|m| m.rss_kib as i64))
            .max()
            .unwrap_or(0);
        s.energy_mwh = telemetry::energy(&s.telemetry);
        parse_hex_log(log, s);
        ensure!(
            s.exit_code == Some(0) && s.wall_s > 0.,
            "{mode} exit {code}: {log}"
        );
        if probe {
            runner::verify(log, e.split('-').next().unwrap(), w)?;
            s.load_trace_sha256 = Some(digest(log.as_bytes()));
        }
        if e.starts_with("hex") && e != "hex-stage2" {
            let expected = if e == "hex-stage3a" { 1 } else { 2 };
            ensure!(
                s.hex_counters.get("engine") == Some(&expected),
                "unconfirmed HEX engine"
            );
            if expected == 2 {
                let diag_nobarrier = if matches!(e, "hex" | "hex-v2")
                    && let Some(v) = hex_env.get("HEX_V2_DIAG_UNSAFE_NO_BARRIERS")
                {
                    v == "1"
                } else {
                    e.ends_with("nobarrier")
                };
                for (key, enabled) in [
                    ("diag_no_barriers", diag_nobarrier),
                    ("profile", profiling),
                    ("hot", e.ends_with("hot")),
                ] {
                    ensure!(
                        s.hex_counters.get(key) == Some(&u64::from(enabled)),
                        "unconfirmed {key}"
                    );
                }
                if profiling {
                    ensure!(
                        s.hex_counters.get("cntfrq").is_some_and(|v| *v > 0)
                            && s.hex_counters.get("t_exec").is_some_and(|v| *v > 0)
                            && ["t_dispatch", "t_compile", "t_ec"]
                                .iter()
                                .all(|k| s.hex_counters.contains_key(*k))
                            && s.host_arm64_features.is_some(),
                        "incomplete timer or host feature profile"
                    );
                }
            }
        }
        if let Some(t) = s.ticks {
            let cache = request.split_whitespace().nth(1).context("cache")?;
            let path = format!("{ROOT}/runs/{e}-{cache}/prefix/drive_c/ttd/save/autosave/exit.sav");
            let o = adb(id).args(["exec-out", "cat", &path]).output()?;
            ensure!(o.status.success(), "save read failed {}", o.status);
            s.save_sha256 = Some(digest(&o.stdout));
            if let Some(oracle) = &self.oracle {
                oracle
                    .borrow_mut()
                    .verify(s, t, o.stdout, probe && e == "native")?;
            } else {
                s.save = Some(save::parse(&o.stdout)?);
                save::check_busy(s, t)?;
            }
        } else {
            s.checksum = Some(stdout.trim().into());
            ensure!(
                stdout.trim() == if w == "cpu" { CPU_SUM } else { CHECKSUM },
                "checksum mismatch: {stdout}"
            );
        }
        Ok(diagnostics.to_owned())
    }
    fn diagnose(
        &self,
        r: &Run,
        e: &str,
        n: u64,
        probe: &pmu::Probe,
        repo: &Path,
        hex_dll: Option<&Path>,
    ) -> pmu::Forensics {
        let hex_env = r.parsed_hex_env().unwrap_or_default();
        let mut f = pmu::Forensics {
            probe: probe.clone(),
            ..Default::default()
        };
        let launch = |pass: &str, ticks: u64, event: &str| -> Result<(Sample, String)> {
            let mode = self.mode(e);
            let command = format!(
                "{e} warm {mode} openttd-gameplay {ticks} {} 0 {pass} {event}",
                r.timeout
            );
            let mut sample = Sample {
                ticks: Some(ticks),
                ..Default::default()
            };
            let data = self.attempt(
                &command,
                &mode,
                e,
                "openttd-gameplay",
                &mut sample,
                false,
                &hex_env,
            )?;
            Ok((sample, data))
        };
        let mut error = |pass: &str, err: anyhow::Error| {
            eprintln!("{e} {pass}: {err:#}");
            f.errors.push(format!("{pass}: {err:#}"));
        };
        let mut baseline_insns: Option<f64> = None;
        for batch in probe.batches() {
            eprintln!("{e} · simpleperf stat · {batch}");
            let pair = (|| -> Result<_> {
                self.cooldown(r)?;
                let (short, a) = launch("stat", 20, &batch)?;
                let (long, b) = launch("stat", n, &batch)?;
                ensure!(
                    !pmu::stat(&a).is_empty() && !pmu::stat(&b).is_empty(),
                    "empty counters: {a} {b}"
                );
                let mut pair = pmu::CounterPair {
                    short,
                    long,
                    raw: [a, b],
                    batch: Some(batch.clone()),
                    audit: None,
                };
                let audit = pair.compute_audit(baseline_insns);
                if baseline_insns.is_none()
                    && pair.is_baseline_pair()
                    && !audit.any_scaled
                    && !audit.warning_present
                    && audit.delta_instructions.is_some_and(|v| v > 0.0)
                {
                    baseline_insns = audit.delta_instructions;
                }
                if audit.multiplexed {
                    eprintln!(
                        "{e} · WARN PMU multiplexing detected in [{batch}]: min_pct={:?} insns_vs_base={:?} warn={}",
                        audit.min_running_pct, audit.insns_vs_baseline, audit.warning_present
                    );
                }
                pair.audit = Some(audit);
                Ok(pair)
            })();
            match pair {
                Ok(p) => f.stats.push(p),
                Err(err) => error(&format!("stat {batch}"), err),
            }
        }
        for wanted in ["cpu-cycles", "task-clock"] {
            let Some(event) = probe
                .events
                .iter()
                .find(|v| v.trim_end_matches(":u") == wanted)
            else {
                continue;
            };
            eprintln!("{e} · simpleperf record · {event}");
            match self
                .cooldown(r)
                .and_then(|_| launch("record", n, event))
                .and_then(|(s, raw)| pmu::report(&raw, s, event))
            {
                Ok(pc) => {
                    f.pc = Some(pc);
                    break;
                }
                Err(err) => error(&format!("record {event}"), err),
            }
        }
        if e == "hex-v2" {
            eprintln!("{e} · HEX_PROFILE=1");
            match self.cooldown(r).and_then(|_| launch("profile", n, "")) {
                Ok((s, _)) => f.profile = Some(s),
                Err(err) => error("profile", err),
            }
        }
        let pe_catalog = smaps::PeCatalog::for_engine(repo, e, hex_dll, &self.manifest);
        for ticks in [20, n] {
            eprintln!("{e} · smaps · {ticks} ticks");
            match self
                .cooldown(r)
                .and_then(|_| launch("smaps", ticks, ""))
                .and_then(|(s, raw)| {
                    let mut snap = smaps::parse(&raw)?;
                    snap.annotate_pe_sections(&pe_catalog);
                    Ok((s, snap))
                })
            {
                Ok(m) => f.memory.push(m),
                Err(err) => error(&format!("smaps {ticks}"), err),
            }
        }
        f
    }
}
impl Backend for Android {
    fn build(&self) -> &Build {
        &self.build
    }
    fn hardware(&self) -> serde_json::Value {
        serde_json::json!(self.device)
    }
    fn hash(&self, key: &str) -> Option<String> {
        if key == "native" {
            return None;
        }
        if key.ends_with(".exe") {
            self.manifest.get(&format!("work/{key}")).cloned()
        } else {
            self.manifest.get(engine_path(key)).cloned()
        }
    }
    fn mode(&self, e: &str) -> String {
        self.modes
            .borrow()
            .get(e)
            .cloned()
            .unwrap_or_else(|| "unavailable".into())
    }
    fn cooldown(&self, r: &Run) -> Result<()> {
        let start = Instant::now();
        loop {
            let raw = shell(
                &self.device.serial,
                &format!("sh {ROOT}/bin/triwizard-device-run.sh sense"),
            )?;
            let state = telemetry::parse(&raw);
            match telemetry::gate(
                &state,
                r.cooldown_temp_c,
                start.elapsed().as_secs(),
                r.cooldown_timeout_s,
            ) {
                Gate::Ready => return Ok(()),
                Gate::Timeout => bail!(
                    "cooldown timed out: battery {:?}, SoC {:?}",
                    state.battery_c,
                    state.soc()
                ),
                Gate::Wait => std::thread::sleep(Duration::from_secs(1)),
            }
        }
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
        ensure!(
            (e == "native" && self.hash(workload_file(e, w)).is_some())
                || (e != "native" && self.hash(e).is_some()),
            "missing deployed {e} (use --include-stage2)"
        );
        let initial = probe && w == "micro";
        let action = if initial { "probe" } else { w };
        let modes = if initial && !r.android_direct_only {
            vec!["android-direct".into(), "android-proot".into()]
        } else if initial {
            vec!["android-direct".into()]
        } else {
            vec![self.mode(e)]
        };
        let hex_env = r.parsed_hex_env()?;
        for mode in modes {
            let cmd = format!(
                "{e} {cache} {mode} {action} {} {} {}",
                s.ticks.unwrap_or(0),
                r.timeout,
                u8::from(probe)
            );
            self.modes.borrow_mut().insert(e.into(), mode.clone());
            match self.attempt(&cmd, &mode, e, w, s, probe, &hex_env) {
                Err(err)
                    if initial
                        && !r.android_direct_only
                        && mode == "android-direct"
                        && s.exit_code != Some(0) =>
                {
                    let reason = format!("direct probe exit {:?}: {err:#}", s.exit_code);
                    eprintln!("{e} {reason}, trying PRoot");
                    *s = Sample {
                        direct_failure: Some(reason),
                        ..Default::default()
                    };
                }
                result => return result.map(|_| ()),
            }
        }
        bail!("no execution mode")
    }
}
fn on_device(
    d: Device,
    r: &Run,
    file: &Mutex<fs::File>,
    repo: &Path,
    hex_dll: Option<&Path>,
) -> Result<()> {
    let mut b = Android::open(d)?;
    let engines = if r.long_baseline() {
        b.oracle = Some(RefCell::default());
        [
            "native",
            "hex-stage3a",
            "hex-v2",
            "fex",
            "fex-tso0",
            "box64ec",
        ]
        .map(String::from)
        .to_vec()
    } else if r.suite.iter().any(|s| s == "bottleneck") {
        [
            "native",
            "hex-stage2",
            "hex-stage3a",
            "hex-v2",
            "hex-v2-diag-nobarrier",
            "fex",
            "fex-tso0",
            "box64ec",
            "hex-v2-profile",
            "hex-v2-hot",
        ]
        .map(String::from)
        .to_vec()
    } else {
        r.engine_names()
    };
    let result = experiment::schedule(&b, r, engines, file, repo).and_then(|last| {
        if r.suite == ["forensics"] {
            let events = pmu::EVENTS.join(" ");
            let cmd = format!(
                "{GUARD}\ncd triwizard\nsh bin/triwizard-device-run.sh perf-probe {events} stalled-cycles-frontend stalled-cycles-backend"
            );
            let log = shell(&b.device.serial, &cmd).unwrap_or_else(|err| format!("{err:#}"));
            let probe = pmu::Probe::parse(log);
            eprintln!("simpleperf probe: {}", probe.log);
            for mut t in last {
                let n = t.baseline.as_ref().context("missing baseline")?.ticks;
                t.row.unix_s = runner::now();
                t.forensics = Some(b.diagnose(r, &t.row.engine, n, &probe, repo, hex_dll));
                t.diagnostic = true;
                t.row.workload = "openttd-forensics".into();
                t.row.samples.clear();
                t.row.ticks_per_s = None;
                t.write(file)?;
            }
        }
        Ok(())
    });
    shell(&b.device.serial, &format!("{GUARD}\nrmdir triwizard/.lock"))?;
    result
}
pub fn run(
    target: &str,
    r: &Run,
    file: &Mutex<fs::File>,
    repo: &Path,
    hex_dll: Option<&Path>,
) -> Result<()> {
    let devices = select(Some(target), false)?;
    let results: Vec<_> = if r.parallel_devices {
        std::thread::scope(|scope| {
            let jobs: Vec<_> = devices
                .into_iter()
                .map(|d| scope.spawn(move || on_device(d, r, file, repo, hex_dll)))
                .collect();
            jobs.into_iter().map(|j| j.join().unwrap()).collect()
        })
    } else {
        devices
            .into_iter()
            .map(|d| on_device(d, r, file, repo, hex_dll))
            .collect()
    };
    let errors = results
        .into_iter()
        .filter_map(Result::err)
        .map(|e| format!("{e:#}"))
        .collect::<Vec<_>>();
    ensure!(errors.is_empty(), "{}", errors.join("\n"));
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn profile_includes_non_numeric_features() {
        let mut sample = Sample::default();
        parse_hex_log(
            "[HEX] engine=2 host_arm64_features=lse,lrcpc,crc32\n[HEX] t_exec=987 cntfrq=19200000\nother t_exec=0",
            &mut sample,
        );
        assert_eq!(
            sample.host_arm64_features.as_deref(),
            Some("lse,lrcpc,crc32")
        );
        assert_eq!(sample.hex_counters["t_exec"], 987);
        assert_eq!(sample.hex_counters["cntfrq"], 19_200_000);
    }
    #[test]
    fn fold_and_older_phone() {
        let raw = "List of devices attached\nR5CX1 device usb:2-1 product:q6q model:SM_F956B\n192.168.1.2:5555 device product:star\nemulator-5554 device product:sdk\nother unauthorized\nabc offline\n";
        assert_eq!(
            attached(raw),
            ["R5CX1", "192.168.1.2:5555", "emulator-5554"]
        );
        let d = parse_device(
            "R5CX1",
            "ro.product.cpu.abi=arm64-v8a\nro.product.model=SM-F956B\nro.soc.model=SM8650\nFeatures : fp asimd atomics lrcpc flagm flagm2 afp sve crc32 pmull\nFeatures : asimd atomics lrcpc flagm flagm2 afp sve crc32 pmull\nfree_kib=40000",
        );
        assert_eq!(d.features.len(), 9);
        assert_eq!(d.soc, "SM8650");
        assert_eq!(d.transport, "usb");
        let old = parse_device(
            "192.168.1.2:5555",
            "ro.board.platform=exynos9810\nFeatures : fp asimd crc32",
        );
        assert_eq!(old.transport, "wifi");
        assert_eq!(old.features, ["asimd", "crc32", "fp"]);
        assert_eq!(
            parse_device("emulator-5554", "ro.product.cpu.abi=x86_64").abi,
            "x86_64"
        );
    }
    #[test]
    fn device_serialization_never_exposes_raw_serial() {
        let fold = parse_device(
            "SECRET_FOLD_SERIAL",
            "ro.product.manufacturer=samsung\nro.product.model=SM-F956B\nro.soc.model=SM8650",
        );
        let pixel = parse_device(
            "SECRET_PIXEL_SERIAL",
            "ro.product.manufacturer=Google\nro.product.model=Pixel 7 Pro\nro.soc.model=GS201",
        );
        let fallback = parse_device("SECRET_FALLBACK_SERIAL", "ro.soc.model=exynos9810");
        assert_eq!(fold.device_id, "galaxy-z-fold6");
        assert_eq!(pixel.device_id, "pixel-7-pro");
        assert_eq!(fallback.device_id, "android-exynos9810");
        for (d, raw) in [
            (&fold, "SECRET_FOLD_SERIAL"),
            (&pixel, "SECRET_PIXEL_SERIAL"),
            (&fallback, "SECRET_FALLBACK_SERIAL"),
        ] {
            let json = serde_json::to_string(d).unwrap();
            assert!(!json.contains(raw), "leaked serial into {json}");
            assert!(!json.contains("\"serial\""), "serial key present in {json}");
            assert!(json.contains(&d.device_id));
        }
        let mut dup = vec![pixel.clone(), pixel];
        dup[1].serial = "SECRET_PIXEL_2".into();
        disambiguate_device_ids(&mut dup);
        assert_eq!(dup[0].device_id, "pixel-7-pro-1");
        assert_eq!(dup[1].device_id, "pixel-7-pro-2");
    }
    #[test]
    fn native_payload_is_incremental_without_an_engine_dll() {
        let mut bundle = Bundle::default();
        bundle
            .add_executables(|w, arm| {
                Ok(PathBuf::from(match (w, arm) {
                    ("openttd", true) => "workloads/openttd.cfg",
                    ("micro", _) => "workloads/microbench.c",
                    ("cpu", _) => "workloads/bench_suite.c",
                    _ => panic!("unexpected payload"),
                }))
            })
            .unwrap();
        let files: Manifest = bundle
            .files
            .iter()
            .map(|(p, f)| (p.clone(), hash(f).unwrap()))
            .collect();
        let old = files
            .clone()
            .into_iter()
            .filter(|(p, _)| !p.contains("arm64"))
            .collect();
        assert_eq!(
            changed(&read_manifest(&manifest_text(&files)).unwrap(), &old),
            [
                "work/bench_suite-arm64.exe",
                "work/microbench-arm64.exe",
                "work/openttd-arm64/openttd.exe"
            ]
        );
        assert_eq!(files.len(), 5);
    }
    #[test]
    fn incremental_update() {
        let mut m = Manifest::from([
            ("engines/hex.dll".into(), "a".repeat(64)),
            ("bin/proot".into(), "b".repeat(64)),
        ]);
        let old = read_manifest(&manifest_text(&m)).unwrap();
        assert!(changed(&m, &old).is_empty());
        m.insert("engines/hex.dll".into(), "c".repeat(64));
        assert_eq!(changed(&m, &old), ["engines/hex.dll"]);
        assert!(!safe("bin/../../sdcard"));
        assert!(!safe("/data/local/tmp"));
        assert!(!safe("sys/x;rm"));
    }
}
