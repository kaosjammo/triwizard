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

#[derive(Debug, Default, Copy, Clone, Serialize, Deserialize, PartialEq, Eq)]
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

#[derive(Debug, Default, Copy, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct PageBreakdown {
    #[serde(default)]
    pub size_kib: u64,
    #[serde(default)]
    pub rss_kib: u64,
    #[serde(default)]
    pub pss_kib: u64,
    #[serde(default)]
    pub shared_clean_kib: u64,
    #[serde(default)]
    pub shared_dirty_kib: u64,
    #[serde(default)]
    pub private_clean_kib: u64,
    #[serde(default)]
    pub private_dirty_kib: u64,
    #[serde(default)]
    pub anonymous_kib: u64,
}

fn close_kib(a: u64, b: u64, min_kib: u64) -> bool {
    (a == 0 && b == 0)
        || a.abs_diff(b) <= min_kib
        || (b > 0 && a.abs_diff(b) as f64 <= 0.01 * b as f64)
}

impl PageBreakdown {
    pub fn is_zero(&self) -> bool {
        *self == Self::default()
    }
    pub fn is_resident(&self) -> bool {
        self.rss_kib > 0
            || self.pss_kib > 0
            || self.shared_clean_kib > 0
            || self.shared_dirty_kib > 0
            || self.private_clean_kib > 0
            || self.private_dirty_kib > 0
            || self.anonymous_kib > 0
    }
    pub fn has_breakdown(&self) -> bool {
        self.shared_clean_kib > 0
            || self.shared_dirty_kib > 0
            || self.private_clean_kib > 0
            || self.private_dirty_kib > 0
            || self.anonymous_kib > 0
    }
    pub fn same_resident(&self, other: &Self) -> bool {
        self.pss_kib == other.pss_kib
            && self.rss_kib == other.rss_kib
            && self.shared_clean_kib == other.shared_clean_kib
            && self.shared_dirty_kib == other.shared_dirty_kib
            && self.private_clean_kib == other.private_clean_kib
            && self.private_dirty_kib == other.private_dirty_kib
            && self.anonymous_kib == other.anonymous_kib
    }
    pub fn as_memory(&self) -> Memory {
        Memory {
            pss: self.pss_kib,
            rss: self.rss_kib,
        }
    }
}

impl std::ops::AddAssign for PageBreakdown {
    fn add_assign(&mut self, other: Self) {
        self.size_kib += other.size_kib;
        self.rss_kib += other.rss_kib;
        self.pss_kib += other.pss_kib;
        self.shared_clean_kib += other.shared_clean_kib;
        self.shared_dirty_kib += other.shared_dirty_kib;
        self.private_clean_kib += other.private_clean_kib;
        self.private_dirty_kib += other.private_dirty_kib;
        self.anonymous_kib += other.anonymous_kib;
    }
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct Mapping {
    pub pid: u32,
    pub comm: String,
    pub start: u64,
    pub end: u64,
    pub offset: u64,
    pub perms: String,
    pub path: String,
    pub bucket: String,
    pub pages: PageBreakdown,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub pe_section: Option<String>,
}

#[derive(Debug, Default, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct ProcessSummary {
    pub pid: u32,
    pub comm: String,
    pub total: PageBreakdown,
    pub rollup: PageBreakdown,
    pub vma_count: usize,
}

impl ProcessSummary {
    pub fn reconciled(&self) -> bool {
        if !close_kib(self.total.pss_kib, self.rollup.pss_kib, 4)
            || !close_kib(self.total.rss_kib, self.rollup.rss_kib, 4)
        {
            return false;
        }
        if self.rollup.has_breakdown() {
            return close_kib(self.total.shared_clean_kib, self.rollup.shared_clean_kib, 4)
                && close_kib(self.total.shared_dirty_kib, self.rollup.shared_dirty_kib, 4)
                && close_kib(self.total.private_clean_kib, self.rollup.private_clean_kib, 4)
                && close_kib(self.total.private_dirty_kib, self.rollup.private_dirty_kib, 4)
                && close_kib(self.total.anonymous_kib, self.rollup.anonymous_kib, 4);
        }
        true
    }
}

#[derive(Debug, Default, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct PeSectionSummary {
    pub by_section: BTreeMap<String, PageBreakdown>,
    pub by_image: BTreeMap<String, BTreeMap<String, PageBreakdown>>,
    pub resolved_images: usize,
}

#[derive(Debug, Default, Serialize, Deserialize)]
pub struct Snapshot {
    pub trigger: String,
    pub pids: BTreeMap<u32, String>,
    pub total: Memory,
    pub rollup: Memory,
    pub buckets: BTreeMap<String, Memory>,
    pub largest: Vec<(u32, String, Memory)>,
    #[serde(default, skip_serializing_if = "PageBreakdown::is_zero")]
    pub total_pages: PageBreakdown,
    #[serde(default, skip_serializing_if = "PageBreakdown::is_zero")]
    pub rollup_pages: PageBreakdown,
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub bucket_pages: BTreeMap<String, PageBreakdown>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub processes: Vec<ProcessSummary>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub mappings: Vec<Mapping>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub pe_sections: Option<PeSectionSummary>,
}

impl Snapshot {
    pub fn reconciled(&self) -> bool {
        let close = |a: u64, b: u64| b > 0 && a.abs_diff(b) as f64 <= 0.01 * b as f64;
        close(self.total.pss, self.rollup.pss) && close(self.total.rss, self.rollup.rss)
    }

    /// Reconcile summed per-mapping, per-bucket, and per-process totals (including all 5
    /// clean/dirty/anonymous breakdown fields) against the snapshot totals and kernel rollup.
    pub fn fully_reconciled(&self) -> bool {
        if !self.reconciled() {
            return false;
        }
        if !self.mappings.is_empty() {
            let mut m_sum = PageBreakdown::default();
            for m in &self.mappings {
                m_sum += m.pages;
            }
            if m_sum.pss_kib != self.total.pss
                || m_sum.rss_kib != self.total.rss
                || !m_sum.same_resident(&self.total_pages)
            {
                return false;
            }
        }
        if !self.bucket_pages.is_empty() {
            let mut b_sum = PageBreakdown::default();
            for b in self.bucket_pages.values() {
                b_sum += *b;
            }
            if !b_sum.same_resident(&self.total_pages) {
                return false;
            }
        }
        if !self.processes.is_empty() {
            if self.processes.len() != self.pids.len() {
                return false;
            }
            let mut p_total = PageBreakdown::default();
            let mut p_rollup = PageBreakdown::default();
            for p in &self.processes {
                if !p.reconciled() {
                    return false;
                }
                p_total += p.total;
                p_rollup += p.rollup;
            }
            if p_total.pss_kib != self.total.pss
                || p_total.rss_kib != self.total.rss
                || p_rollup.pss_kib != self.rollup.pss
                || p_rollup.rss_kib != self.rollup.rss
                || !p_total.same_resident(&self.total_pages)
                || !p_rollup.same_resident(&self.rollup_pages)
            {
                return false;
            }
        }
        if self.rollup_pages.has_breakdown() {
            let tol = 4u64.saturating_mul(self.pids.len().max(1) as u64);
            if !close_kib(
                self.total_pages.shared_clean_kib,
                self.rollup_pages.shared_clean_kib,
                tol,
            ) || !close_kib(
                self.total_pages.shared_dirty_kib,
                self.rollup_pages.shared_dirty_kib,
                tol,
            ) || !close_kib(
                self.total_pages.private_clean_kib,
                self.rollup_pages.private_clean_kib,
                tol,
            ) || !close_kib(
                self.total_pages.private_dirty_kib,
                self.rollup_pages.private_dirty_kib,
                tol,
            ) || !close_kib(
                self.total_pages.anonymous_kib,
                self.rollup_pages.anonymous_kib,
                tol,
            ) {
                return false;
            }
        }
        true
    }
}

fn redact_home_segments(s: &str) -> String {
    let mut cur = s.to_owned();
    for marker in ["/home/", "/Users/"] {
        while let Some(idx) = cur.find(marker) {
            let mut after = idx + marker.len();
            while after < cur.len() && cur.as_bytes()[after] == b'/' {
                after += 1;
            }
            let user_end = cur[after..]
                .find(['/', ' ', '\t', ']'])
                .map_or(cur.len(), |o| after + o);
            let mut prefix_end = idx;
            while prefix_end > 0 && cur.as_bytes()[prefix_end - 1] == b'/' {
                prefix_end -= 1;
            }
            let mut next = String::with_capacity(cur.len());
            next.push_str(&cur[..prefix_end]);
            next.push_str("<host>");
            next.push_str(&cur[user_end..]);
            cur = next;
        }
    }
    cur
}

fn redact_wine_user_dir(s: &str) -> String {
    let lower = s.to_ascii_lowercase();
    for needle in ["drive_c/users/", "<drive_c>/users/"] {
        if let Some(idx) = lower.find(needle) {
            let marker_end = idx + needle.len();
            let mut start = marker_end;
            while start < s.len() && s.as_bytes()[start] == b'/' {
                start += 1;
            }
            let end = s[start..]
                .find(['/', ' ', '\t', ']'])
                .map_or(s.len(), |o| start + o);
            let uname = &s[start..end];
            if !uname.is_empty()
                && !matches!(
                    uname.to_ascii_lowercase().as_str(),
                    "public" | "default" | "steamuser" | "<user>"
                )
            {
                let mut out = String::with_capacity(s.len());
                out.push_str(&s[..marker_end]);
                out.push_str("<user>");
                out.push_str(&s[end..]);
                return out;
            }
        }
    }
    s.to_owned()
}

/// Sanitize a VMA backing path so host `/home/...`, `/Users/...`, and Wine `users/<name>/`
/// directories never leak into archived JSONL or HTML reports.
pub fn sanitize_path(raw: &str) -> String {
    let trimmed = raw.trim();
    if trimmed.is_empty() {
        return String::new();
    }
    let (core, deleted) = match trimmed.strip_suffix(" (deleted)") {
        Some(base) => (base, true),
        None => (trimmed, false),
    };
    let mut out = if core.starts_with('[') && core.ends_with(']') {
        if redact_home_segments(core) != core || redact_wine_user_dir(core) != core {
            "[anon:redacted]".to_owned()
        } else {
            core.to_owned()
        }
    } else if let Some(rest) = core.strip_prefix("/data/local/tmp/triwizard/sys/") {
        format!("<sys>/{rest}")
    } else if let Some(rest) = core.strip_prefix("/data/local/tmp/triwizard/runs/") {
        if let Some((_, drive)) = rest.split_once("/prefix/drive_c/") {
            format!("<drive_c>/{drive}")
        } else {
            format!("<run>/{rest}")
        }
    } else if let Some(rest) = core.strip_prefix("/data/local/tmp/triwizard/") {
        format!("<triwizard>/{rest}")
    } else if let Some(rest) = core.strip_prefix("/work/prefix/drive_c/") {
        format!("<drive_c>/{rest}")
    } else if let Some(rest) = core.strip_prefix("/work/") {
        format!("<work>/{rest}")
    } else if let Some((_, tail)) = core.split_once("/prefix/drive_c/") {
        format!("<drive_c>/{tail}")
    } else if let Some((_, tail)) = core.split_once("/.toolchain/arm64-sysroot/") {
        format!("<sys>/{tail}")
    } else {
        core.to_owned()
    };
    if !(out.starts_with('[') && out.ends_with(']')) {
        out = redact_home_segments(&out);
        if let Some(rest) = out.strip_prefix("<host>") {
            let trimmed_rest = rest.trim_matches('/');
            if trimmed_rest.is_empty() {
                out = "<host>".to_owned();
            } else if trimmed_rest.contains('/') {
                let file = trimmed_rest.rsplit('/').next().unwrap_or("redacted");
                out = format!("<host>/{file}");
            }
        }
        out = redact_wine_user_dir(&out);
    }
    if deleted {
        out.push_str(" (deleted)");
    }
    out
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

fn page_breakdown<'a>(
    lines: &mut std::iter::Peekable<impl Iterator<Item = &'a str>>,
) -> Result<PageBreakdown> {
    let mut out = PageBreakdown::default();
    let (mut pss, mut rss) = (None, None);
    let mut seen_size = false;
    let mut seen_sc = false;
    let mut seen_sd = false;
    let mut seen_pc = false;
    let mut seen_pd = false;
    let mut seen_anon = false;
    while let Some(line) = lines.peek() {
        let Some((key, rest)) = line.split_once(':') else {
            break;
        };
        if key.contains(' ') {
            break;
        }
        let parse_kib = || -> Result<u64> {
            Ok(rest
                .split_whitespace()
                .next()
                .context("missing KiB")?
                .parse()?)
        };
        match key {
            "Pss" => {
                ensure!(pss.replace(parse_kib()?).is_none(), "duplicate Pss");
            }
            "Rss" => {
                ensure!(rss.replace(parse_kib()?).is_none(), "duplicate Rss");
            }
            "Size" => {
                ensure!(!seen_size, "duplicate Size");
                seen_size = true;
                out.size_kib = parse_kib()?;
            }
            "Shared_Clean" => {
                ensure!(!seen_sc, "duplicate Shared_Clean");
                seen_sc = true;
                out.shared_clean_kib = parse_kib()?;
            }
            "Shared_Dirty" => {
                ensure!(!seen_sd, "duplicate Shared_Dirty");
                seen_sd = true;
                out.shared_dirty_kib = parse_kib()?;
            }
            "Private_Clean" => {
                ensure!(!seen_pc, "duplicate Private_Clean");
                seen_pc = true;
                out.private_clean_kib = parse_kib()?;
            }
            "Private_Dirty" => {
                ensure!(!seen_pd, "duplicate Private_Dirty");
                seen_pd = true;
                out.private_dirty_kib = parse_kib()?;
            }
            "Anonymous" => {
                ensure!(!seen_anon, "duplicate Anonymous");
                seen_anon = true;
                out.anonymous_kib = parse_kib()?;
            }
            _ => {}
        }
        lines.next();
    }
    out.pss_kib = pss.context("missing Pss")?;
    out.rss_kib = rss.context("missing Rss")?;
    Ok(out)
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
        let pid: u32 = id.parse()?;
        ensure!(
            snap.pids.insert(pid, name.into()).is_none(),
            "duplicate PID"
        );
        let mut count = 0usize;
        let mut proc_total = PageBreakdown::default();
        loop {
            let line = lines.next().context("incomplete smaps")?;
            if line == "TW-ROLLUP" {
                break;
            }
            let mut fields = line.split_whitespace();
            let range = fields.next().context("missing range")?;
            let perms = fields.next().context("missing permissions")?;
            let offset_hex = fields.next().context("missing offset")?;
            ensure!(
                fields.next().is_some() && fields.next().is_some(),
                "bad VMA header"
            );
            let (start_hex, end_hex) = range.split_once('-').context("bad VMA range")?;
            let start = u64::from_str_radix(start_hex, 16).context("bad VMA start")?;
            let end = u64::from_str_radix(end_hex, 16).context("bad VMA end")?;
            ensure!(end >= start, "inverted VMA range {range}");
            let offset = u64::from_str_radix(offset_hex, 16).context("bad VMA offset")?;
            let raw_path = fields.collect::<Vec<_>>().join(" ");
            let path = sanitize_path(&raw_path);
            let key = classify(perms, &path, name.starts_with("wineserver"));
            let mut pages = page_breakdown(&mut lines)?;
            if pages.size_kib == 0 && end > start {
                pages.size_kib = (end - start).div_ceil(1024);
            }
            let m = pages.as_memory();
            *snap.buckets.entry(key.into()).or_default() += m;
            *snap.bucket_pages.entry(key.into()).or_default() += pages;
            snap.total += m;
            snap.total_pages += pages;
            proc_total += pages;
            if key == "anon_rw_private" {
                snap.largest.push((pid, format!("{range} {path}"), m));
            }
            if pages.is_resident() {
                snap.mappings.push(Mapping {
                    pid,
                    comm: name.into(),
                    start,
                    end,
                    offset,
                    perms: perms.into(),
                    path,
                    bucket: key.into(),
                    pages,
                    pe_section: None,
                });
            }
            count += 1;
        }
        ensure!(count > 0, "empty smaps");
        if lines.peek().is_some_and(|s| s.ends_with("[rollup]")) {
            lines.next();
        }
        let rollup_pages = page_breakdown(&mut lines)?;
        snap.rollup += rollup_pages.as_memory();
        snap.rollup_pages += rollup_pages;
        snap.processes.push(ProcessSummary {
            pid,
            comm: name.into(),
            total: proc_total,
            rollup: rollup_pages,
            vma_count: count,
        });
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

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct PeSection {
    pub name: String,
    pub virtual_address: u64,
    pub virtual_size: u64,
    pub raw_offset: u64,
    pub raw_size: u64,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct PeLayout {
    pub size_of_headers: u64,
    pub size_of_image: u64,
    pub sections: Vec<PeSection>,
}

fn le_u16(b: &[u8], off: usize) -> Option<u16> {
    let end = off.checked_add(2)?;
    let s = b.get(off..end)?;
    Some(u16::from_le_bytes([s[0], s[1]]))
}

fn le_u32(b: &[u8], off: usize) -> Option<u32> {
    let end = off.checked_add(4)?;
    let s = b.get(off..end)?;
    Some(u32::from_le_bytes([s[0], s[1], s[2], s[3]]))
}

/// Parse PE/COFF section headers directly from an image byte slice.
pub fn parse_pe_sections(bytes: &[u8]) -> Option<PeLayout> {
    if bytes.get(0..2) != Some(b"MZ") {
        return None;
    }
    let pe_off = le_u32(bytes, 0x3c)? as usize;
    if bytes.get(pe_off..pe_off.checked_add(4)?) != Some(b"PE\0\0") {
        return None;
    }
    let coff = pe_off.checked_add(4)?;
    let num_sections = le_u16(bytes, coff.checked_add(2)?)? as usize;
    let symtab_off = le_u32(bytes, coff.checked_add(8)?)? as usize;
    let num_syms = le_u32(bytes, coff.checked_add(12)?)? as usize;
    let opt_size = le_u16(bytes, coff.checked_add(16)?)? as usize;
    let opt = coff.checked_add(20)?;
    let magic = le_u16(bytes, opt)?;
    if !matches!(magic, 0x10b | 0x20b) || opt_size < 64 {
        return None;
    }
    let size_of_image = le_u32(bytes, opt.checked_add(56)?)? as u64;
    let size_of_headers = le_u32(bytes, opt.checked_add(60)?)? as u64;
    let strtab_off = if symtab_off > 0 && num_syms > 0 {
        symtab_off.checked_add(num_syms.checked_mul(18)?)
    } else {
        None
    };

    let mut sec_off = opt.checked_add(opt_size)?;
    let mut sections = Vec::with_capacity(num_sections.min(128));
    for _ in 0..num_sections {
        let sec_end = sec_off.checked_add(40)?;
        let sec = bytes.get(sec_off..sec_end)?;
        let raw_name = &sec[0..8];
        let raw_str = std::str::from_utf8(raw_name)
            .ok()
            .unwrap_or("")
            .trim_end_matches('\0');
        let name = if let Some(rest) = raw_str.strip_prefix('/')
            && let Ok(so) = rest.parse::<usize>()
            && let Some(base) = strtab_off
            && let Some(tail) = bytes.get(base.checked_add(so)?..)
        {
            let end = tail.iter().position(|&c| c == 0).unwrap_or(tail.len());
            String::from_utf8_lossy(&tail[..end]).into_owned()
        } else {
            raw_str.to_owned()
        };
        let virtual_size = le_u32(sec, 8)? as u64;
        let virtual_address = le_u32(sec, 12)? as u64;
        let raw_size = le_u32(sec, 16)? as u64;
        let raw_offset = le_u32(sec, 20)? as u64;
        sections.push(PeSection {
            name: if name.is_empty() {
                "unknown".into()
            } else {
                name
            },
            virtual_address,
            virtual_size,
            raw_offset,
            raw_size,
        });
        sec_off = sec_end;
    }
    Some(PeLayout {
        size_of_headers,
        size_of_image,
        sections,
    })
}

fn page_align_up(n: u64) -> u64 {
    (n.saturating_add(4095)) & !4095
}

fn overlaps(a_lo: u64, a_hi: u64, b_lo: u64, b_hi: u64) -> bool {
    a_lo < b_hi && b_lo < a_hi
}

impl PeLayout {
    /// Classify a file-backed VMA `[file_off, file_off + vma_len)` against PE header and raw sections.
    /// Returns an exact section name (or `"header"`), `"mixed"` if multiple sections overlap, or `"unknown"`.
    pub fn section_for_file_range(&self, file_off: u64, vma_len: u64) -> String {
        if vma_len == 0 {
            return "unknown".into();
        }
        let v_end = file_off.saturating_add(vma_len);
        let mut hit: Option<&str> = None;
        if self.size_of_headers > 0 && overlaps(file_off, v_end, 0, self.size_of_headers) {
            hit = Some("header");
        }
        for s in &self.sections {
            if s.raw_size == 0 {
                continue;
            }
            let s_lo = s.raw_offset;
            let s_hi = s.raw_offset.saturating_add(s.raw_size);
            if overlaps(file_off, v_end, s_lo, s_hi) {
                match hit {
                    None => hit = Some(s.name.as_str()),
                    Some(prev) if prev == s.name.as_str() => {}
                    Some(_) => return "mixed".into(),
                }
            }
        }
        hit.unwrap_or("unknown").to_owned()
    }

    /// Classify a virtual RVA range `[rva_start, rva_end)` inside a mapped PE image.
    pub fn section_for_rva_range(&self, rva_start: u64, rva_end: u64) -> String {
        if rva_end <= rva_start || rva_start >= page_align_up(self.size_of_image) {
            return "unknown".into();
        }
        let mut hit: Option<&str> = None;
        if self.size_of_headers > 0
            && overlaps(rva_start, rva_end, 0, page_align_up(self.size_of_headers))
        {
            hit = Some("header");
        }
        for s in &self.sections {
            let span = s.virtual_size.max(s.raw_size);
            if span == 0 {
                continue;
            }
            let s_lo = s.virtual_address;
            let s_hi = s.virtual_address.saturating_add(page_align_up(span));
            if overlaps(rva_start, rva_end, s_lo, s_hi) {
                match hit {
                    None => hit = Some(s.name.as_str()),
                    Some(prev) if prev == s.name.as_str() => {}
                    Some(_) => return "mixed".into(),
                }
            }
        }
        hit.unwrap_or("unknown").to_owned()
    }
}

#[derive(Default, Debug)]
pub struct PeCatalog {
    layouts: BTreeMap<String, PeLayout>,
}

impl PeCatalog {
    pub fn insert_bytes(&mut self, name: &str, bytes: &[u8]) -> bool {
        if let Some(layout) = parse_pe_sections(bytes) {
            self.layouts.insert(name.to_ascii_lowercase(), layout);
            true
        } else {
            false
        }
    }

    pub fn insert_file_verified(
        &mut self,
        key: &str,
        path: &Path,
        expected_sha256: Option<&str>,
    ) -> bool {
        let Ok(bytes) = fs::read(path) else {
            return false;
        };
        if let Some(want) = expected_sha256
            && digest(&bytes) != want
        {
            return false;
        }
        self.insert_bytes(key, &bytes)
    }

    fn add_wine_dir(
        &mut self,
        dir: &Path,
        arch_prefix: &str,
        manifest_prefix: &str,
        manifest: &BTreeMap<String, String>,
    ) {
        let Ok(entries) = fs::read_dir(dir) else {
            return;
        };
        for entry in entries.flatten() {
            let p = entry.path();
            if p.is_file()
                && let Some(ext) = p.extension().and_then(|e| e.to_str())
                && matches!(
                    ext.to_ascii_lowercase().as_str(),
                    "dll" | "exe" | "drv" | "sys"
                )
            {
                let Some(file) = p.file_name().and_then(|s| s.to_str()) else {
                    continue;
                };
                let manifest_key = format!("{manifest_prefix}/{file}");
                let expected = manifest.get(&manifest_key).map(String::as_str);
                let Ok(bytes) = fs::read(&p) else {
                    continue;
                };
                if let Some(want) = expected
                    && digest(&bytes) != want
                {
                    continue;
                }
                if let Some(layout) = parse_pe_sections(&bytes) {
                    let lower = file.to_ascii_lowercase();
                    self.layouts
                        .insert(format!("{arch_prefix}/{lower}"), layout.clone());
                    self.layouts.entry(lower).or_insert(layout);
                }
            }
        }
    }

    /// Build a manifest-verified, engine-aware PE catalog from local Hangover Wine sysroot and
    /// workload caches. When `manifest` contains an expected SHA-256 for an image, local files
    /// whose digest does not match are skipped so rebuilt or custom binaries never mis-join.
    pub fn for_engine(
        repo: &Path,
        engine: &str,
        hex_dll_override: Option<&Path>,
        manifest: &BTreeMap<String, String>,
    ) -> Self {
        let mut cat = Self::default();
        if engine == "native" {
            cat.insert_file_verified(
                "openttd.exe",
                Path::new(".cache/workloads/openttd-arm64/openttd.exe"),
                manifest
                    .get("work/openttd-arm64/openttd.exe")
                    .map(String::as_str),
            );
        } else {
            cat.insert_file_verified(
                "openttd.exe",
                &repo.join(".cache/openttd/openttd.exe"),
                manifest.get("work/ttd/openttd.exe").map(String::as_str),
            );
        }
        let hex_manifest_key = if engine == "hex-stage2" {
            "engines/stage2/hex.dll"
        } else {
            "engines/hex.dll"
        };
        let hex_expected = manifest.get(hex_manifest_key).map(String::as_str);
        let default_hex = if engine == "hex-stage2" {
            PathBuf::from(".cache/hex.dll")
        } else {
            repo.join("target/hex-dll/hex.dll")
        };
        let hex_path = hex_dll_override.unwrap_or(&default_hex);
        cat.insert_file_verified("hex.dll", hex_path, hex_expected);
        cat.insert_file_verified(
            "box64ec.dll",
            Path::new(".cache/engines/box64ec/box64ec.dll"),
            manifest
                .get("engines/libarm64ecbox64.dll")
                .map(String::as_str),
        );
        cat.add_wine_dir(
            &repo.join(".toolchain/arm64-sysroot/usr/lib/wine/aarch64-windows"),
            "aarch64-windows",
            "sys/usr/lib/wine/aarch64-windows",
            manifest,
        );
        cat.add_wine_dir(
            &repo.join(".toolchain/arm64-sysroot/usr/lib/wine/x86_64-windows"),
            "x86_64-windows",
            "sys/usr/lib/wine/x86_64-windows",
            manifest,
        );
        cat
    }

    pub fn get_for_path(&self, name: &str, vma_path: &str) -> Option<&PeLayout> {
        let lower_name = name.to_ascii_lowercase();
        let lower_path = vma_path.to_ascii_lowercase();
        if lower_path.contains("/x86_64-windows/") {
            return self.layouts.get(&format!("x86_64-windows/{lower_name}"));
        }
        if lower_path.contains("/aarch64-windows/") {
            return self.layouts.get(&format!("aarch64-windows/{lower_name}"));
        }
        self.layouts.get(&lower_name)
    }
}

fn pe_image_name(path: &str) -> Option<(String, bool)> {
    let clean = path.trim_end_matches(" (deleted)");
    if let Some((_, rest)) = clean.split_once("tw-pe:") {
        let name = rest.trim_end_matches(']');
        if !name.is_empty() {
            return Some((name.to_ascii_lowercase(), true));
        }
    }
    let file = clean.rsplit('/').next().unwrap_or_default();
    let lower = file.to_ascii_lowercase();
    if lower.ends_with(".dll") || lower.ends_with(".exe") {
        Some((lower, false))
    } else {
        None
    }
}

fn is_pe_bucket(bucket: &str) -> bool {
    matches!(bucket, "pe_images" | "hex.dll" | "fex" | "box64ec")
}

impl Snapshot {
    /// Join resident PE mappings (`pe_images`, `hex.dll`, `fex`, `box64ec`) against PE/COFF
    /// section tables in `catalog`. Preserves mixed/unmatched mappings explicitly as `"mixed"` / `"unknown"`.
    pub fn annotate_pe_sections(&mut self, catalog: &PeCatalog) {
        if self.mappings.is_empty() {
            return;
        }
        // Discover verified image base addresses per `(pid, image_name)` from `offset == 0`
        // file-backed PE header mappings (or unique file-backed section offsets if the header
        // page had zero RSS) so anonymous `[anon:tw-pe:<name>]` VMAs can be joined by exact RVA.
        let mut bases: BTreeMap<(u32, String), Vec<u64>> = BTreeMap::new();
        for m in &self.mappings {
            if !is_pe_bucket(&m.bucket) || m.end < m.start {
                continue;
            }
            if let Some((name, is_anon_tw)) = pe_image_name(&m.path)
                && !is_anon_tw
            {
                if m.offset == 0 {
                    bases.entry((m.pid, name)).or_default().push(m.start);
                } else if let Some(layout) = catalog.get_for_path(&name, &m.path) {
                    let mut matches = layout
                        .sections
                        .iter()
                        .filter(|s| s.raw_size > 0 && s.raw_offset == m.offset);
                    if let (Some(sec), None) = (matches.next(), matches.next())
                        && let Some(base) = m.start.checked_sub(sec.virtual_address)
                    {
                        let list = bases.entry((m.pid, name)).or_default();
                        if !list.contains(&base) {
                            list.push(base);
                        }
                    }
                }
            }
        }

        let mut summary = PeSectionSummary::default();
        let mut resolved = std::collections::BTreeSet::new();
        let mut any_pe = false;
        for m in &mut self.mappings {
            if !is_pe_bucket(&m.bucket) {
                continue;
            }
            let Some((img, is_anon_tw)) = pe_image_name(&m.path) else {
                continue;
            };
            any_pe = true;
            let section = if m.end < m.start {
                "unknown".into()
            } else if let Some(layout) = catalog.get_for_path(&img, &m.path) {
                resolved.insert(img.clone());
                let vma_len = m.end - m.start;
                if !is_anon_tw {
                    layout.section_for_file_range(m.offset, vma_len)
                } else if let Some(cands) = bases.get(&(m.pid, img.clone())) {
                    let img_span = page_align_up(layout.size_of_image);
                    let mut matched_base = None;
                    for &base in cands {
                        if m.start >= base && m.end <= base.saturating_add(img_span) {
                            matched_base = Some(base);
                            break;
                        }
                    }
                    match matched_base {
                        Some(base) => match (m.start.checked_sub(base), m.end.checked_sub(base)) {
                            (Some(rs), Some(re)) => layout.section_for_rva_range(rs, re),
                            _ => "unknown".into(),
                        },
                        None => "unknown".into(),
                    }
                } else {
                    "unknown".into()
                }
            } else {
                "unknown".into()
            };
            m.pe_section = Some(section.clone());
            *summary.by_section.entry(section.clone()).or_default() += m.pages;
            *summary
                .by_image
                .entry(img)
                .or_default()
                .entry(section)
                .or_default() += m.pages;
        }
        if any_pe {
            summary.resolved_images = resolved.len();
            self.pe_sections = Some(summary);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn synthetic_pe(sections: &[(&str, u32, u32, u32, u32)], size_of_image: u32) -> Vec<u8> {
        let pe_off = 0x80usize;
        let opt_size = 0xf0usize; // PE32+ optional header
        let sec_table = pe_off + 4 + 20 + opt_size;
        let mut buf = vec![0u8; sec_table + sections.len() * 40 + 0x200];
        buf[0..2].copy_from_slice(b"MZ");
        buf[0x3c..0x40].copy_from_slice(&(pe_off as u32).to_le_bytes());
        buf[pe_off..pe_off + 4].copy_from_slice(b"PE\0\0");
        let coff = pe_off + 4;
        buf[coff + 2..coff + 4].copy_from_slice(&(sections.len() as u16).to_le_bytes());
        buf[coff + 16..coff + 18].copy_from_slice(&(opt_size as u16).to_le_bytes());
        let opt = coff + 20;
        buf[opt..opt + 2].copy_from_slice(&0x20bu16.to_le_bytes());
        buf[opt + 56..opt + 60].copy_from_slice(&size_of_image.to_le_bytes());
        buf[opt + 60..opt + 64].copy_from_slice(&0x400u32.to_le_bytes());
        for (i, &(name, vsz, va, rsz, roff)) in sections.iter().enumerate() {
            let s = sec_table + i * 40;
            let nb = name.as_bytes();
            buf[s..s + nb.len().min(8)].copy_from_slice(&nb[..nb.len().min(8)]);
            buf[s + 8..s + 12].copy_from_slice(&vsz.to_le_bytes());
            buf[s + 12..s + 16].copy_from_slice(&va.to_le_bytes());
            buf[s + 16..s + 20].copy_from_slice(&rsz.to_le_bytes());
            buf[s + 20..s + 24].copy_from_slice(&roff.to_le_bytes());
        }
        buf
    }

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
        assert!(s.fully_reconciled());
        assert_eq!(s.total, Memory { pss: 100, rss: 200 });
        assert_eq!(s.largest.len(), 1);
        assert_eq!(s.mappings.len(), 10);
        assert_eq!(s.processes.len(), 2);
        for key in BUCKETS {
            assert_eq!(s.buckets[key].pss, 10);
        }
        assert!(!parse(&raw.replace("91 kB", "95 kB")).unwrap().reconciled());
        assert!(parse(raw.trim_end_matches("TW-END\n")).is_err());
        assert!(parse(&raw.replace("Pss: 10 kB", "")).is_err());
    }

    #[test]
    fn per_mapping_breakdown_sanitization_and_pe_section_join() {
        let pe = synthetic_pe(
            &[
                (".text", 0x2000, 0x1000, 0x2000, 0x1000),
                (".rdata", 0x1000, 0x3000, 0x800, 0x3000),
                (".data", 0x800, 0x4000, 0x800, 0x3800), // shares 4 KiB file page with .rdata!
            ],
            0x5000,
        );
        let mut cat = PeCatalog::default();
        assert!(cat.insert_bytes("game.exe", &pe));

        let raw = "\
TW-SNAPSHOT exit-save
TW-PID 100 wine
140000000-140001000 r--p 00000000 00:00 1 /home/alice/secret/prefix/drive_c/ttd/game.exe
Size: 4 kB
Rss: 4 kB
Pss: 4 kB
Shared_Clean: 0 kB
Shared_Dirty: 0 kB
Private_Clean: 4 kB
Private_Dirty: 0 kB
Anonymous: 0 kB
140001000-140003000 r-xp 00000000 00:00 0 [anon:tw-pe:game.exe]
Size: 8 kB
Rss: 8 kB
Pss: 8 kB
Shared_Clean: 0 kB
Shared_Dirty: 0 kB
Private_Clean: 0 kB
Private_Dirty: 8 kB
Anonymous: 8 kB
140003000-140004000 r--p 00003000 00:00 1 /data/local/tmp/triwizard/runs/hex-v2-warm/prefix/drive_c/ttd/game.exe
Size: 4 kB
Rss: 4 kB
Pss: 2 kB
Shared_Clean: 4 kB
Shared_Dirty: 0 kB
Private_Clean: 0 kB
Private_Dirty: 0 kB
Anonymous: 0 kB
140008000-140009000 r--p 00000000 00:00 2 /data/local/tmp/triwizard/sys/usr/lib/wine/aarch64-windows/missing.dll
Size: 4 kB
Rss: 4 kB
Pss: 4 kB
Shared_Clean: 0 kB
Shared_Dirty: 0 kB
Private_Clean: 4 kB
Private_Dirty: 0 kB
Anonymous: 0 kB
140010000-140020000 ---p 00000000 00:00 0
Size: 64 kB
Rss: 0 kB
Pss: 0 kB
Shared_Clean: 0 kB
Shared_Dirty: 0 kB
Private_Clean: 0 kB
Private_Dirty: 0 kB
Anonymous: 0 kB
TW-ROLLUP
Pss: 18 kB
Rss: 20 kB
Shared_Clean: 4 kB
Shared_Dirty: 0 kB
Private_Clean: 8 kB
Private_Dirty: 8 kB
Anonymous: 8 kB
TW-END
";
        let mut snap = parse(raw).unwrap();
        assert!(snap.fully_reconciled());
        // Zero-RSS guard VMA is excluded from resident mappings while still counted in vma_count.
        assert_eq!(snap.mappings.len(), 4);
        assert_eq!(snap.processes[0].vma_count, 5);
        assert!(snap.processes[0].reconciled());
        assert_eq!(snap.total_pages.shared_clean_kib, 4);
        assert_eq!(snap.total_pages.private_clean_kib, 8);
        assert_eq!(snap.total_pages.private_dirty_kib, 8);
        assert_eq!(snap.total_pages.anonymous_kib, 8);
        // Host `/home/alice/...` path must be sanitized.
        assert_eq!(snap.mappings[0].path, "<drive_c>/ttd/game.exe");
        assert!(!snap.mappings[0].path.contains("alice"));
        assert_eq!(snap.mappings[2].path, "<drive_c>/ttd/game.exe");
        assert_eq!(
            snap.mappings[3].path,
            "<sys>/usr/lib/wine/aarch64-windows/missing.dll"
        );

        snap.annotate_pe_sections(&cat);
        assert_eq!(snap.mappings[0].pe_section.as_deref(), Some("header"));
        // Anonymous [anon:tw-pe:game.exe] joined via verified sibling image base -> exact `.text`!
        assert_eq!(snap.mappings[1].pe_section.as_deref(), Some(".text"));
        // File range 0x3000..0x4000 overlaps both .rdata (0x3000..0x3800) and .data (0x3800..0x4000) -> mixed!
        assert_eq!(snap.mappings[2].pe_section.as_deref(), Some("mixed"));
        // Unresolved DLL preserved explicitly as unknown.
        assert_eq!(snap.mappings[3].pe_section.as_deref(), Some("unknown"));

        let pe_sum = snap.pe_sections.as_ref().unwrap();
        assert_eq!(pe_sum.resolved_images, 1);
        assert_eq!(pe_sum.by_section["header"].pss_kib, 4);
        assert_eq!(pe_sum.by_section[".text"].pss_kib, 8);
        assert_eq!(pe_sum.by_section["mixed"].pss_kib, 2);
        assert_eq!(pe_sum.by_section["unknown"].pss_kib, 4);

        // Even when the header page has Rss=0 (not resident), a sibling file-backed section
        // VMA recovers the exact image base for `[anon:tw-pe:game.exe]`.
        let raw_no_hdr = "\
TW-SNAPSHOT exit-save
TW-PID 101 wine
140001000-140003000 r-xp 00000000 00:00 0 [anon:tw-pe:game.exe]
Size: 8 kB
Rss: 8 kB
Pss: 8 kB
140003000-140004000 r--p 00003000 00:00 1 /data/local/tmp/triwizard/runs/hex-v2-warm/prefix/drive_c/ttd/game.exe
Size: 4 kB
Rss: 4 kB
Pss: 4 kB
TW-ROLLUP
Pss: 12 kB
Rss: 12 kB
TW-END
";
        let mut snap2 = parse(raw_no_hdr).unwrap();
        snap2.annotate_pe_sections(&cat);
        assert_eq!(snap2.mappings[0].pe_section.as_deref(), Some(".text"));
        assert_eq!(snap2.mappings[1].pe_section.as_deref(), Some("mixed"));
    }

    #[test]
    fn legacy_snapshot_json_deserializes_with_defaults() {
        let legacy = r#"{"trigger":"exit-save","pids":{"10":"wine"},"total":{"pss":100,"rss":200},"rollup":{"pss":100,"rss":200},"buckets":{"pe_images":{"pss":100,"rss":200}},"largest":[]}"#;
        let snap: Snapshot = serde_json::from_str(legacy).unwrap();
        assert!(snap.reconciled());
        assert!(snap.fully_reconciled());
        assert!(snap.mappings.is_empty());
        assert!(snap.processes.is_empty());
        assert!(snap.total_pages.is_zero());
        assert!(snap.pe_sections.is_none());
    }

    #[test]
    fn sanitize_path_redacts_host_paths_and_preserves_deleted() {
        assert_eq!(sanitize_path("/home/alice"), "<host>");
        assert_eq!(sanitize_path("/home/alice/"), "<host>");
        assert_eq!(
            sanitize_path("/home/alice/projects/hex/target/hex.dll"),
            "<host>/hex.dll"
        );
        assert_eq!(
            sanitize_path("/memfd:/home/alice/foo"),
            "/memfd:<host>/foo"
        );
        assert_eq!(sanitize_path("//home/alice/foo"), "<host>/foo");
        assert_eq!(sanitize_path("/var/home/alice/foo"), "/var<host>/foo");
        assert_eq!(
            sanitize_path("/Users/bob/wine/prefix/drive_c/windows/ntdll.dll (deleted)"),
            "<drive_c>/windows/ntdll.dll (deleted)"
        );
        assert_eq!(
            sanitize_path(
                "/data/local/tmp/triwizard/runs/hex-v2-warm/prefix/drive_c/users/alice/AppData/x.dll"
            ),
            "<drive_c>/users/<user>/AppData/x.dll"
        );
        assert_eq!(
            sanitize_path(
                "/data/local/tmp/triwizard/runs/hex-v2-warm/prefix/drive_c/users/Public/x.dll"
            ),
            "<drive_c>/users/Public/x.dll"
        );
        assert_eq!(
            sanitize_path("[anon:tw-pe:openttd.exe]"),
            "[anon:tw-pe:openttd.exe]"
        );
        assert_eq!(sanitize_path("[anon:/home/alice/foo]"), "[anon:redacted]");
        assert_eq!(sanitize_path("/home//alice"), "<host>");
        assert_eq!(sanitize_path("/Users//bob"), "<host>");
        assert_eq!(sanitize_path("/var/home//alice/foo"), "/var<host>/foo");
        assert_eq!(sanitize_path("/memfd:/home//alice/foo"), "/memfd:<host>/foo");
        assert_eq!(
            sanitize_path(
                "/data/local/tmp/triwizard/runs/x/prefix/drive_c/users//alice/AppData/x.dll"
            ),
            "<drive_c>/users/<user>/AppData/x.dll"
        );
        assert_eq!(
            sanitize_path("[anon:drive_c/users/alice/foo]"),
            "[anon:redacted]"
        );
    }

    #[test]
    fn reconciliation_catches_cross_process_cancellation_and_breakdown_drift() {
        // PID 10 has +20 KiB vs rollup, PID 20 has -20 KiB vs rollup: aggregate cancels out,
        // so `reconciled()` passes, but `fully_reconciled()` MUST catch the per-process drift.
        let raw = "\
TW-SNAPSHOT exit-save
TW-PID 10 wine
1000-2000 rw-p 0 00:00 0 [heap]
Size: 100 kB
Rss: 120 kB
Pss: 120 kB
Shared_Clean: 0 kB
Shared_Dirty: 0 kB
Private_Clean: 0 kB
Private_Dirty: 120 kB
Anonymous: 120 kB
TW-ROLLUP
Pss: 100 kB
Rss: 120 kB
Shared_Clean: 0 kB
Shared_Dirty: 0 kB
Private_Clean: 0 kB
Private_Dirty: 120 kB
Anonymous: 120 kB
TW-END
TW-PID 20 wineserver
1000-2000 rw-p 0 00:00 0 [heap]
Size: 100 kB
Rss: 80 kB
Pss: 80 kB
Shared_Clean: 0 kB
Shared_Dirty: 0 kB
Private_Clean: 0 kB
Private_Dirty: 80 kB
Anonymous: 80 kB
TW-ROLLUP
Pss: 100 kB
Rss: 80 kB
Shared_Clean: 0 kB
Shared_Dirty: 0 kB
Private_Clean: 0 kB
Private_Dirty: 80 kB
Anonymous: 80 kB
TW-END
";
        let snap = parse(raw).unwrap();
        assert!(snap.reconciled());
        assert!(!snap.fully_reconciled());

        // Matching PSS/RSS but drifted Private_Dirty vs rollup must also fail fully_reconciled().
        let drifted_pd = "\
TW-SNAPSHOT exit-save
TW-PID 10 wine
1000-2000 rw-p 0 00:00 0 [heap]
Size: 100 kB
Rss: 100 kB
Pss: 100 kB
Shared_Clean: 0 kB
Shared_Dirty: 0 kB
Private_Clean: 0 kB
Private_Dirty: 100 kB
Anonymous: 100 kB
TW-ROLLUP
Pss: 100 kB
Rss: 100 kB
Shared_Clean: 0 kB
Shared_Dirty: 0 kB
Private_Clean: 50 kB
Private_Dirty: 50 kB
Anonymous: 100 kB
TW-END
";
        let mut s2 = parse(drifted_pd).unwrap();
        assert!(s2.reconciled());
        assert!(!s2.fully_reconciled());

        // Missing process entry (processes.len() != pids.len()) fails fully_reconciled().
        s2.rollup_pages.private_clean_kib = 0;
        s2.rollup_pages.private_dirty_kib = 100;
        s2.processes[0].rollup.private_clean_kib = 0;
        s2.processes[0].rollup.private_dirty_kib = 100;
        assert!(s2.fully_reconciled());
        s2.pids.insert(99, "orphan".into());
        assert!(!s2.fully_reconciled());
    }

    #[test]
    fn pe_parser_bounds_inverted_vma_manifest_verification_and_arch_disambiguation() {
        // Inverted VMA range rejected by parse().
        let inverted = "TW-SNAPSHOT live\nTW-PID 1 wine\n2000-1000 r-xp 0 00:00 0\nPss: 4 kB\nRss: 4 kB\nTW-ROLLUP\nPss: 4 kB\nRss: 4 kB\nTW-END\n";
        assert!(parse(inverted).is_err());

        // Overflowing e_lfanew and truncated 40-byte section header return None cleanly.
        let mut bad_pe = vec![0u8; 0x200];
        bad_pe[0..2].copy_from_slice(b"MZ");
        bad_pe[0x3c..0x40].copy_from_slice(&u32::MAX.to_le_bytes());
        assert!(parse_pe_sections(&bad_pe).is_none());

        let mut trunc = synthetic_pe(&[(".text", 0x1000, 0x1000, 0x1000, 0x1000)], 0x2000);
        // Truncate inside the 40-byte section header (keep only 28 bytes of section table).
        trunc.truncate(0x80 + 4 + 20 + 0xf0 + 28);
        assert!(parse_pe_sections(&trunc).is_none());

        // Arch disambiguation: aarch64-windows vs x86_64-windows with distinct layouts.
        let pe_arm = synthetic_pe(&[(".text", 0x1000, 0x1000, 0x1000, 0x1000)], 0x2000);
        let pe_x64 = synthetic_pe(&[(".rdata", 0x1000, 0x1000, 0x1000, 0x1000)], 0x2000);
        let mut cat = PeCatalog::default();
        assert!(cat.insert_bytes("aarch64-windows/foo.dll", &pe_arm));
        assert!(cat.insert_bytes("x86_64-windows/foo.dll", &pe_x64));
        assert!(cat.insert_bytes("foo.dll", &pe_arm));
        assert_eq!(
            cat.get_for_path("foo.dll", "<sys>/usr/lib/wine/aarch64-windows/foo.dll")
                .unwrap()
                .section_for_file_range(0x1000, 0x1000),
            ".text"
        );
        assert_eq!(
            cat.get_for_path("foo.dll", "<sys>/usr/lib/wine/x86_64-windows/foo.dll")
                .unwrap()
                .section_for_file_range(0x1000, 0x1000),
            ".rdata"
        );
        // Arch-specific path MUST NOT fall back to opposite arch's unqualified entry when missing.
        let mut cat_arm_only = PeCatalog::default();
        assert!(cat_arm_only.insert_bytes("aarch64-windows/foo.dll", &pe_arm));
        assert!(cat_arm_only.insert_bytes("foo.dll", &pe_arm));
        assert!(
            cat_arm_only
                .get_for_path("foo.dll", "<sys>/usr/lib/wine/x86_64-windows/foo.dll")
                .is_none()
        );

        // Manifest SHA-256 verification rejects mismatched local PE files.
        let tmp = std::env::temp_dir().join(format!("tw-pe-verify-{}.dll", std::process::id()));
        fs::write(&tmp, &pe_arm).unwrap();
        let good_sha = digest(&pe_arm);
        let wrong_sha = "0".repeat(64);
        let mut cat2 = PeCatalog::default();
        assert!(!cat2.insert_file_verified("hex.dll", &tmp, Some(&wrong_sha)));
        assert!(cat2.get_for_path("hex.dll", "<drive_c>/hex.dll").is_none());
        assert!(cat2.insert_file_verified("hex.dll", &tmp, Some(&good_sha)));
        assert!(cat2.get_for_path("hex.dll", "<drive_c>/hex.dll").is_some());
        let _ = fs::remove_file(&tmp);

        // Handcrafted inverted Mapping in annotate_pe_sections never panics.
        let mut snap = Snapshot::default();
        snap.mappings.push(Mapping {
            pid: 1,
            comm: "wine".into(),
            start: 0x2000,
            end: 0x1000,
            offset: 0,
            perms: "r-xp".into(),
            path: "[anon:tw-pe:foo.dll]".into(),
            bucket: "pe_images".into(),
            pages: PageBreakdown {
                pss_kib: 4,
                rss_kib: 4,
                ..Default::default()
            },
            pe_section: None,
        });
        snap.annotate_pe_sections(&cat);
        assert_eq!(snap.mappings[0].pe_section.as_deref(), Some("unknown"));
    }
}
