mod android;
mod experiment;
mod pmu;
mod report;
mod runner;
mod save;
mod smaps;
mod stats;
mod telemetry;

use anyhow::{Context, Result, bail, ensure};
use clap::{Args, Parser, Subcommand};
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use std::{
    collections::BTreeMap,
    fs,
    path::{Path, PathBuf},
    process::Command,
};

const BOX: &str = "16efb02c7c16982541886158e2de7e0990500788fd46da0338e12aab2a51594b";
const FEX: &str = "c374dbee9a58cdb4ce9f727b0d7af9269e6043fdb0f7f4e1608a797cd7af7cf0";
const OTTD: &str = "90c82ddd0136088cd705c95cbe3e249dd9455a5a2fc142693286e23b118e0af7";
const CPU_SUM: &str = "TRIWIZARD 50cd7709";
const CHECKSUM: &str = "TRIWIZARD aba8e2f9";
const OTTD_ARM: &str = "65a9ca9aeb01d00dbffdc98ff96d19a87652cd3be188a9487b188a13de86c812";
const NATIVE: &str = "native-arm64-wine";
const TRANSLATORS: [&str; 3] = ["hex", "fex", "box64ec"];
const ENGINES: [&str; 4] = ["native", "hex", "fex", "box64ec"];

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Ord, PartialOrd, clap::ValueEnum)]
enum Engine {
    Native,
    #[value(alias = "hex-v2", alias = "potter", alias = "potter-v2")]
    Hex,
    Fex,
    Box64ec,
}
impl Run {
    fn long_baseline(&self) -> bool {
        self.suite
            .iter()
            .any(|s| matches!(s.as_str(), "long-baseline" | "forensics"))
    }

    fn engine_names(&self) -> Vec<String> {
        use clap::ValueEnum;
        self.engines
            .iter()
            .map(|e| e.to_possible_value().unwrap().get_name().into())
            .collect()
    }

    fn parsed_hex_env(&self) -> Result<BTreeMap<String, String>> {
        parse_hex_env(&self.hex_env)
    }
}

/// Validate repeatable `--hex-env KEY=VAL` overrides for A/B ablations without shell-injection risk.
pub(crate) fn parse_hex_env(raw: &[String]) -> Result<BTreeMap<String, String>> {
    const RESERVED: [&str; 4] = ["HEX_ENGINE", "HEX_PROFILE", "HEX_V2_HOT", "HEX_JIT_MAP"];
    let mut map = BTreeMap::new();
    for entry in raw {
        let Some((k, v)) = entry.split_once('=') else {
            bail!("invalid --hex-env {entry:?}: expected KEY=VAL");
        };
        ensure!(
            k.starts_with("HEX_")
                && k.len() >= 5
                && k.len() <= 64
                && k.bytes()
                    .all(|b| b.is_ascii_uppercase() || b.is_ascii_digit() || b == b'_'),
            "invalid --hex-env key {k:?}: must match HEX_[A-Z0-9_]+"
        );
        ensure!(
            !RESERVED.contains(&k),
            "reserved --hex-env key {k:?} is managed by TRIWIZARD"
        );
        ensure!(
            !v.is_empty()
                && v.len() <= 64
                && v.bytes()
                    .all(|b| b.is_ascii_alphanumeric() || b"._-".contains(&b)),
            "invalid --hex-env value for {k}: only [A-Za-z0-9._-] allowed"
        );
        ensure!(
            map.insert(k.to_owned(), v.to_owned()).is_none(),
            "duplicate --hex-env key {k}"
        );
    }
    Ok(map)
}

pub(crate) fn format_hex_env(map: &BTreeMap<String, String>) -> String {
    map.iter()
        .map(|(k, v)| format!("{k}={v}"))
        .collect::<Vec<_>>()
        .join(",")
}
fn openttd_hash(e: &str) -> &'static str {
    if e == "native" { OTTD_ARM } else { OTTD }
}
fn workload_file(e: &str, w: &str) -> &'static str {
    match (e == "native", w) {
        (true, "micro") => "microbench-arm64.exe",
        (true, "cpu") => "bench_suite-arm64.exe",
        (true, _) => "openttd-arm64/openttd.exe",
        (false, "micro") => "microbench.exe",
        (false, "cpu") => "bench_suite.exe",
        (false, _) => "ttd/openttd.exe",
    }
}
fn probe_name(e: &str) -> &'static str {
    if e == "native" {
        NATIVE
    } else {
        dll(e.split('-').next().unwrap())
    }
}
fn valid_engine(r: &Row) -> bool {
    let base = r.engine.split('-').next().unwrap();
    ENGINES.contains(&base)
        && (base != "native" || r.engine == "native")
        && r.probe.as_deref() == Some(probe_name(&r.engine))
        && if base == "native" {
            r.dll_sha256.is_none()
        } else {
            r.dll_sha256
                .as_deref()
                .is_some_and(|sha| recognised_engine(base, sha))
        }
}

fn dll(e: &str) -> &'static str {
    match e {
        "hex" => "hex.dll",
        "fex" => "libarm64ecfex.dll",
        "box64ec" => "box64ec.dll",
        _ => unreachable!(),
    }
}
fn recognised_engine(e: &str, sha: &str) -> bool {
    if sha.len() != 64 || !sha.bytes().all(|b| b.is_ascii_hexdigit()) {
        return false;
    }
    match e {
        "fex" => sha == FEX,
        "box64ec" => sha == BOX,
        "hex" => sha != FEX && sha != BOX,
        _ => false,
    }
}
fn digest(bytes: &[u8]) -> String {
    format!("{:x}", Sha256::digest(bytes))
}
fn hash(p: impl AsRef<Path>) -> Result<String> {
    Ok(digest(
        &fs::read(&p).with_context(|| p.as_ref().display().to_string())?,
    ))
}
fn output(c: &mut Command) -> Result<String> {
    let o = c.output()?;
    ensure!(
        o.status.success(),
        "command {c:?} failed: {}",
        String::from_utf8_lossy(&o.stderr)
    );
    Ok(String::from_utf8(o.stdout)?.trim().into())
}
#[derive(Parser)]
#[command(
    version,
    about = "TRIWIZARD | ARM64EC diagnostic and regression laboratory"
)]
struct Cli {
    #[arg(long, global = true)]
    hex_repo: Option<PathBuf>,
    #[arg(long, global = true)]
    hex_dll: Option<PathBuf>,
    #[command(subcommand)]
    command: Action,
}
#[derive(Subcommand)]
enum Action {
    Check,
    Devices {
        #[arg(long)]
        all: bool,
        #[arg(long)]
        json: bool,
    },
    Deploy {
        #[arg(long)]
        device: String,
        #[arg(long)]
        include_stage2: bool,
    },
    Clean {
        #[arg(long)]
        device: String,
    },
    Run(Run),
    Compare {
        #[arg(long)]
        baseline: String,
        #[arg(long)]
        candidate: String,
    },
    Report {
        #[arg(long,num_args=1..)]
        input: Vec<String>,
        #[arg(long)]
        output: PathBuf,
        #[arg(long,default_value="html",value_parser=["html"])]
        format: String,
    },
}
#[derive(Args)]
struct Run {
    #[arg(long,default_value_t=format!("lab-{}",runner::now()))]
    label: String,
    #[arg(long)]
    device: Option<String>,
    #[arg(long)]
    parallel_devices: bool,
    /// Fail a direct probe instead of retrying under PRoot.
    #[arg(long)]
    android_direct_only: bool,
    #[arg(long, default_value_t = 34.0)]
    cooldown_temp_c: f64,
    #[arg(long, default_value_t = 180)]
    cooldown_timeout_s: u64,
    #[arg(long,default_value_t=15,value_parser=clap::value_parser!(u32).range(1..))]
    sustained_mins: u32,
    /// Minimum paired seconds before accepting the first long-baseline round.
    #[arg(long, default_value_t = 1.5)]
    min_delta_s: f64,
    #[arg(long,default_value_if("suite","long-baseline","50000"),default_value_if("suite","forensics","50000"),value_parser=clap::value_parser!(u64).range(21..=2147483647))]
    ticks: Option<u64>,
    #[arg(
        long,
        value_delimiter = ',',
        default_value = "native,hex,fex,box64ec",
        value_enum
    )]
    engines: Vec<Engine>,
    #[arg(long,value_delimiter=',',default_value="full",value_parser=["long-baseline","forensics","micro","openttd","full","cpu","cpu-suite","startup","gameplay","sustained","bottleneck","openttd-startup","openttd-gameplay","openttd-sustained"])]
    suite: Vec<String>,
    #[arg(long,default_value_t=3,default_value_if("suite","long-baseline","5"),default_value_if("suite","forensics","5"),value_parser=clap::value_parser!(u32).range(1..))]
    iterations: u32,
    #[arg(long,value_parser=clap::value_parser!(u32).range(1..))]
    micro_iterations: Option<u32>,
    #[arg(long, default_value_t = 12345)]
    seed: u64,
    #[arg(long)]
    cold_and_warm: bool,
    /// Measure only the 100-tick simulation. No paired slope is estimated.
    #[arg(long)]
    ticks_100_only: bool,
    #[arg(long,default_value_t=360,value_parser=clap::value_parser!(u32).range(1..))]
    timeout: u32,
    /// Extra HEX_* env overrides for A/B ablations (repeatable, e.g. --hex-env HEX_INDIRECT_PIC=0).
    #[arg(long = "hex-env", value_name = "KEY=VAL")]
    hex_env: Vec<String>,
}
#[derive(Clone, Debug, Serialize, Deserialize, PartialEq, Eq, PartialOrd, Ord)]
struct Build {
    mode: String,
    host: String,
    wine: String,
    wine_sha256: String,
    ntdll_sha256: String,
    qemu_sha256: Option<String>,
    hex_git: String,
    compiler: String,
    config_sha256: String,
}
#[derive(Clone, Debug, Serialize, Deserialize, Default)]
struct Sample {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    elapsed_s: Option<f64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    load_trace_sha256: Option<String>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    telemetry: Vec<telemetry::Reading>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    energy_mwh: Option<f64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    direct_failure: Option<String>,
    ticks: Option<u64>,
    wall_s: f64,
    user_s: f64,
    sys_s: f64,
    peak_rss_kib: i64,
    exit_code: Option<i32>,
    hex_counters: BTreeMap<String, u64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    host_arm64_features: Option<String>,
    checksum: Option<String>,
    save: Option<save::State>,
    save_sha256: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    canonical_sha256: Option<String>,
    failure: Option<String>,
}
#[derive(Clone, Debug, Serialize, Deserialize)]
struct Row {
    schema: u32,
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    ticks_100_only: bool,
    label: String,
    unix_s: u64,
    build: Build,
    engine: String,
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    hex_env: BTreeMap<String, String>,
    dll_sha256: Option<String>,
    workload: String,
    exe_sha256: String,
    iteration: u32,
    position: usize,
    seed: u64,
    cache: String,
    probe: Option<String>,
    samples: Vec<Sample>,
    startup_s: Option<f64>,
    ticks_per_s: Option<f64>,
    failure: Option<String>,
}
struct Lab {
    root: PathBuf,
    repo: PathBuf,
    sys: PathBuf,
    qemu: PathBuf,
    hex: PathBuf,
    build: Build,
}
impl Lab {
    fn new(repo: &Path, custom: Option<&Path>) -> Result<Self> {
        let root = std::env::current_dir()?;
        let repo = repo.canonicalize()?;
        let sys = repo.join(".toolchain/arm64-sysroot");
        let qemu = repo.join(".toolchain/bin/qemu-aarch64");
        let hex = custom
            .map(Path::to_owned)
            .unwrap_or_else(|| repo.join("target/hex-dll/hex.dll"));
        let host = output(Command::new("uname").arg("-smr"))?;
        let mode = match (std::env::consts::ARCH, host.split_whitespace().last()) {
            ("x86_64", Some("x86_64")) => "diagnostic-qemu",
            ("aarch64", Some("aarch64")) => "native-arm64",
            _ => bail!("unsupported host {host}"),
        };
        let wine = sys.join("usr/bin/wine");
        let mut cmd = if mode == "diagnostic-qemu" {
            let mut c = Command::new(&qemu);
            c.arg("-L").arg(&sys).arg(&wine);
            c
        } else {
            Command::new(&wine)
        };
        let version = output(cmd.arg("--version"))?;
        ensure!(
            version == "wine-12.0-rc3 (Hangover)",
            "unexpected Wine {version}"
        );
        let build = Build {
            mode: mode.into(),
            host,
            wine: version,
            wine_sha256: hash(wine)?,
            ntdll_sha256: hash(sys.join("usr/lib/wine/aarch64-windows/ntdll.dll"))?,
            qemu_sha256: (mode == "diagnostic-qemu")
                .then(|| hash(&qemu))
                .transpose()?,
            hex_git: output(
                Command::new("git")
                    .arg("-C")
                    .arg(&repo)
                    .args(["rev-parse", "HEAD"]),
            )?,
            compiler: output(
                Command::new(repo.join(".toolchain/llvm-mingw/bin/x86_64-w64-mingw32-clang"))
                    .arg("--version"),
            )?
            .lines()
            .next()
            .unwrap_or_default()
            .into(),
            config_sha256: hash("workloads/openttd.cfg")?,
        };
        ensure!(
            build.wine_sha256 == "b51c9870768eb76e1741de2dfc667aaf2a39ef941bfa76ea0a5a5674aaa9d3bf"
                && build.ntdll_sha256
                    == "364b432211333ae107a8f34dae2ceed7b4f0385d84800bbbb999d93d83ab5c02",
            "Wine or ntdll does not match the reference distribution"
        );
        Ok(Self {
            root,
            repo,
            sys,
            qemu,
            hex,
            build,
        })
    }
    fn engine(&self, e: &str) -> Result<(PathBuf, String)> {
        let p = match e {
            "hex" => self.hex.clone(),
            "fex" => self.sys.join("usr/lib/wine/aarch64-windows").join(dll(e)),
            "box64ec" => self.root.join(".cache/engines/box64ec/box64ec.dll"),
            _ => bail!("no translator for {e}"),
        };
        let bytes =
            fs::read(&p).with_context(|| format!("{} unavailable at {}", e, p.display()))?;
        let sha = digest(&bytes);
        ensure!(recognised_engine(e, &sha), "unexpected {e} SHA-256 {sha}");
        let info = output(
            Command::new(self.repo.join(".toolchain/llvm-mingw/bin/llvm-readobj"))
                .args(["--file-headers", "--coff-exports"])
                .arg(&p),
        )?;
        ensure!(
            info.contains("Machine: IMAGE_FILE_MACHINE_ARM64EC ")
                && ["BeginSimulation", "DispatchJump", "ProcessInit"]
                    .iter()
                    .all(|name| info
                        .lines()
                        .any(|l| l.trim().strip_prefix("Name: ") == Some(*name))),
            "invalid ARM64EC machine or simulator exports"
        );
        Ok((p, sha))
    }
}
fn main() -> Result<()> {
    if std::env::args_os().nth(1).as_deref() == Some(std::ffi::OsStr::new("__supervise")) {
        return runner::supervise();
    }
    let cli = Cli::parse();
    let hex_repo = cli
        .hex_repo
        .or_else(|| std::env::var_os("HEX_ROOT").map(PathBuf::from))
        .unwrap_or_else(|| PathBuf::from("../hex"));
    if let Action::Run(r) = &cli.command {
        r.parsed_hex_env()?;
        if r.long_baseline() {
            ensure!(
                r.device.is_some() && r.suite.len() == 1 && !r.cold_and_warm,
                "long-baseline and forensics each require a standalone warm Android run"
            );
            ensure!(
                r.min_delta_s.is_finite() && r.min_delta_s > 0.,
                "invalid --min-delta-s"
            );
        }
    }
    match cli.command {
        Action::Devices { all, json } => android::devices(all, json),
        Action::Clean { device } => android::clean(&device),
        Action::Run(r) if r.device.is_some() => {
            experiment::run(None, r, &hex_repo, cli.hex_dll.as_deref())
        }
        Action::Compare {
            baseline,
            candidate,
        } => report::compare(&baseline, &candidate),
        Action::Report { input, output, .. } => report::html(&input, &output),
        a => {
            let lab = Lab::new(&hex_repo, cli.hex_dll.as_deref())?;
            println!("{}", serde_json::to_string_pretty(&lab.build)?);
            match a {
                Action::Deploy {
                    device,
                    include_stage2,
                } => android::deploy(lab, &device, include_stage2),
                Action::Check => {
                    let mut ok = true;
                    for e in TRANSLATORS {
                        match lab.engine(e) {
                            Ok((p, sha)) => println!("OK {e} {sha} {}", p.display()),
                            Err(err) => {
                                ok = false;
                                println!("UNAVAILABLE {e} {err:#}")
                            }
                        }
                    }
                    ensure!(
                        hash(lab.repo.join(".cache/openttd/openttd.exe"))? == OTTD,
                        "OpenTTD mismatch"
                    );
                    println!("OK OpenTTD 16.0 {OTTD}");
                    runner::native_game(&lab)?;
                    for w in ["micro", "cpu"] {
                        let exe = runner::compile(&lab, &lab.root.join(".cache"), w, true)?;
                        println!("OK native {w} {}", hash(exe)?);
                    }
                    println!("OK {NATIVE} OpenTTD 16.0 {OTTD_ARM}");
                    ensure!(ok, "one or more engines unavailable");
                    Ok(())
                }
                Action::Run(r) if r.suite.iter().any(|s| s == "openttd") => {
                    ensure!(
                        r.device.is_none()
                            && r.suite
                                .iter()
                                .all(|s| matches!(s.as_str(), "micro" | "openttd")),
                        "legacy openttd runs only on the host"
                    );
                    runner::run(lab, r)
                }
                Action::Run(r) => experiment::run(Some(lab), r, &hex_repo, cli.hex_dll.as_deref()),
                _ => unreachable!(),
            }
        }
    }
}

#[cfg(test)]
mod hex_env_tests {
    use super::*;

    #[test]
    fn hex_env_parses_valid_ab_overrides_and_formats_deterministically() {
        let Action::Run(r) = Cli::try_parse_from([
            "tw",
            "run",
            "--hex-env",
            "HEX_LOOP_ALIGN=16",
            "--hex-env",
            "HEX_INDIRECT_PIC=0",
        ])
        .unwrap()
        .command
        else {
            panic!()
        };
        let map = r.parsed_hex_env().unwrap();
        assert_eq!(map["HEX_INDIRECT_PIC"], "0");
        assert_eq!(map["HEX_LOOP_ALIGN"], "16");
        assert_eq!(
            format_hex_env(&map),
            "HEX_INDIRECT_PIC=0,HEX_LOOP_ALIGN=16"
        );
    }

    #[test]
    fn hex_env_rejects_shell_injection_reserved_and_duplicates() {
        let bad_cases = [
            vec!["HEX_INDIRECT_PIC"],                  // missing =
            vec!["FOO=1"],                             // non-HEX_ prefix
            vec!["HEX_=1"],                            // empty suffix
            vec!["HEX_lower=1"],                       // lowercase key
            vec!["HEX_ENGINE=stage3a"],                // reserved
            vec!["HEX_PROFILE=1"],                     // reserved
            vec!["HEX_V2_HOT=1"],                      // reserved
            vec!["HEX_JIT_MAP=/tmp/x"],                // reserved
            vec!["HEX_INDIRECT_PIC="],                 // empty value
            vec!["HEX_INDIRECT_PIC=0;id"],             // shell separator
            vec!["HEX_INDIRECT_PIC=$(id)"],            // command substitution
            vec!["HEX_INDIRECT_PIC=`id`"],             // backtick
            vec!["HEX_INDIRECT_PIC=0 'x'"],            // spaces/quotes
            vec!["HEX_INDIRECT_PIC=/etc/passwd"],      // path slash
            vec!["HEX_INDIRECT_PIC=0", "HEX_INDIRECT_PIC=1"], // duplicate
        ];
        for case in bad_cases {
            let owned: Vec<String> = case.into_iter().map(String::from).collect();
            assert!(parse_hex_env(&owned).is_err(), "must reject {owned:?}");
        }
    }
}
