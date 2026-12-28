// One accounting owner per mapping. Wineserver takes precedence over VMA
// type so the process subtotal can be stacked without double counting.
use super::*;
pub const BUCKETS: [&str; 10] = [
    "rwx_jit_slabs",
    "anon_rw_private",
    "thread_stacks",
    "hex.dll",
    "fex",
    "box64ec",
    "pe_images",
    "wine_unix_libs",
    "wineserver",
    "other",
];

#[derive(Debug, Default, Copy, Clone, Serialize, Deserialize, PartialEq)]
pub struct Memory {
    pub pss: u64,
    pub rss: u64,
}
impl std::ops::AddAssign for Memory {
    fn add_assign(&mut self, other: Self) {
        self.pss += other.pss;
        self.rss += other.rss;
    }
}
#[derive(Debug, Default, Serialize, Deserialize)]
pub struct Snapshot {
    pub trigger: String,
    pub pids: BTreeMap<u32, String>,
    pub total: Memory,
    pub rollup: Memory,
    pub buckets: BTreeMap<String, Memory>,
    pub largest: Vec<(u32, String, Memory)>,
}
impl Snapshot {
    pub fn reconciled(&self) -> bool {
        let close = |a: u64, b: u64| b > 0 && a.abs_diff(b) as f64 <= 0.01 * b as f64;
        close(self.total.pss, self.rollup.pss) && close(self.total.rss, self.rollup.rss)
    }
}
fn classify(perms: &str, path: &str, server: bool) -> &'static str {
    let path = path.trim_end_matches(" (deleted)").to_ascii_lowercase();
    let file = path.rsplit('/').next().unwrap_or_default();
    let anon = path.is_empty()
        || path == "[heap]"
        || path.starts_with("[anon:")
        || path.starts_with("[anon_shmem:");
    if server {
        "wineserver"
    } else if path.starts_with("[stack")
        || path.starts_with("[anon:stack")
        || path.contains("stack guard")
    {
        "thread_stacks"
    } else if file == "hex.dll" || path.contains("tw-pe:hex.dll") {
        "hex.dll"
    } else if matches!(file, "libarm64ecfex.dll" | "fex.dll")
        || path.contains("tw-pe:libarm64ecfex.dll")
    {
        "fex"
    } else if matches!(file, "box64ec.dll" | "libarm64ecbox64.dll")
        || path.contains("tw-pe:box64ec.dll")
    {
        "box64ec"
    } else if file.ends_with(".dll") || file.ends_with(".exe") || path.contains("tw-pe:") {
        "pe_images"
    } else if file.ends_with(".so") || file.contains(".so.") {
        "wine_unix_libs"
    } else if anon && perms.starts_with("rwx") {
        "rwx_jit_slabs"
    } else if anon && perms == "rw-p" {
        "anon_rw_private"
    } else {
        "other"
    }
}

fn memory<'a>(lines: &mut std::iter::Peekable<impl Iterator<Item = &'a str>>) -> Result<Memory> {
    let (mut pss, mut rss) = (None, None);
    while let Some(line) = lines.peek() {
        let Some((key, rest)) = line.split_once(':') else {
            break;
        };
        if key.contains(' ') {
            break;
        }
        if matches!(key, "Pss" | "Rss") {
            let slot = if key == "Pss" { &mut pss } else { &mut rss };
            ensure!(
                slot.replace(
                    rest.split_whitespace()
                        .next()
                        .context("missing KiB")?
                        .parse()?
                )
                .is_none(),
                "duplicate {key}"
            );
        }
        lines.next();
    }
    Ok(Memory {
        pss: pss.context("missing Pss")?,
        rss: rss.context("missing Rss")?,
    })
}

pub fn parse(text: &str) -> Result<Snapshot> {
    let mut snap = Snapshot::default();
    let mut lines = text.lines().filter(|l| !l.is_empty()).peekable();
    snap.trigger = lines
        .next()
        .and_then(|l| l.strip_prefix("TW-SNAPSHOT "))
        .context("no complete pre-exit snapshot")?
        .into();
    while let Some(header) = lines.next() {
        let (id, name) = header
            .strip_prefix("TW-PID ")
            .and_then(|s| s.split_once(' '))
            .context("bad PID header")?;
        let pid = id.parse()?;
        ensure!(
            snap.pids.insert(pid, name.into()).is_none(),
            "duplicate PID"
        );
        let mut count = 0;
        loop {
            let line = lines.next().context("incomplete smaps")?;
            if line == "TW-ROLLUP" {
                break;
            }
            let mut fields = line.split_whitespace();
            let range = fields.next().context("missing range")?;
            let perms = fields.next().context("missing permissions")?;
            ensure!(
                range.contains('-') && fields.nth(2).is_some(),
                "bad VMA header"
            );
            let path = fields.collect::<Vec<_>>().join(" ");
            let key = classify(perms, &path, name.starts_with("wineserver"));
            let m = memory(&mut lines)?;
            *snap.buckets.entry(key.into()).or_default() += m;
            snap.total += m;
            if key == "anon_rw_private" {
                snap.largest.push((pid, format!("{range} {path}"), m));
            }
            count += 1;
        }
        ensure!(count > 0, "empty smaps");
        if lines.peek().is_some_and(|s| s.ends_with("[rollup]")) {
            lines.next();
        }
        snap.rollup += memory(&mut lines)?;
        ensure!(lines.next() == Some("TW-END"), "incomplete PID snapshot");
    }
    ensure!(
        !snap.pids.is_empty() && snap.total.rss > 0,
        "empty snapshot"
    );
    snap.largest.sort_by_key(|v| std::cmp::Reverse(v.2.pss));
    snap.largest.truncate(5);
    Ok(snap)
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn tree_matches_rollup_and_excludes_server_from_heap() {
        let mut raw = String::from("TW-SNAPSHOT exit-save\nTW-PID 31 wine\n");
        for (i, (perms, path)) in [
            ("rwxp", ""),
            ("rw-p", "[heap]"),
            ("rw-p", "[stack:44]"),
            ("r-xp", "/x/hex.dll"),
            ("r-xp", "/x/libarm64ecfex.dll"),
            ("r-xp", "/x/box64ec.dll"),
            ("r--p", "/x/ntdll.dll"),
            ("r--p", "/x/ntdll.so"),
            ("r--s", "/abc"),
        ]
        .iter()
        .enumerate()
        {
            raw += &format!(
                "{i}000-ffff {perms} 0 00:00 0 {path}\nSize: 50 kB\nRss: 20 kB\nPss: 10 kB\nVmFlags: rd\n"
            );
        }
        raw += "TW-ROLLUP\n0000-ffff ---p 0 00:00 0 [rollup]\nPss: 91 kB\nRss: 180 kB\nTW-END\nTW-PID 44 wineserver\n0-1 rw-p 0 00:00 0\nPss: 10 kB\nRss: 20 kB\nTW-ROLLUP\nPss: 10 kB\nRss: 20 kB\nTW-END\n";
        let s = parse(&raw).unwrap();
        assert!(s.reconciled());
        assert_eq!(s.total, Memory { pss: 100, rss: 200 });
        assert_eq!(s.largest.len(), 1);
        for key in BUCKETS {
            assert_eq!(s.buckets[key].pss, 10);
        }
        assert!(!parse(&raw.replace("91 kB", "95 kB")).unwrap().reconciled());
        assert!(parse(raw.trim_end_matches("TW-END\n")).is_err());
        assert!(parse(&raw.replace("Pss: 10 kB", "")).is_err());
    }
}
