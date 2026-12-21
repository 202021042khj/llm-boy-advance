//! Lexical path check (spec §10.8.2 "요청 경로 처리" step 1–2). Platform independent:
//! the Windows rules (device names, ADS, 8.3, trailing dot/space, UNC, drive forms) are
//! applied on every OS so a workspace shared between machines gets the same verdict.
//! Output is a list of plain components relative to the workspace root.

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RelPath(pub Vec<String>);

impl RelPath {
    pub fn as_string(&self) -> String { if self.0.is_empty() { ".".into() } else { self.0.join("/") } }
    pub fn file_name(&self) -> Option<&str> { self.0.last().map(|s| s.as_str()) }
    pub fn parent(&self) -> RelPath { let mut v = self.0.clone(); v.pop(); RelPath(v) }
    pub fn is_root(&self) -> bool { self.0.is_empty() }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum PathErr { Control, DevicePrefix, Unc, DriveRelative, RootRelative, Outside, Ads, Device(String), TrailingDotSpace(String), ShortName(String), Escapes, Empty }

impl std::fmt::Display for PathErr {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            PathErr::Control => write!(f, "control character in path"),
            PathErr::DevicePrefix => write!(f, "device namespace path"),
            PathErr::Unc => write!(f, "network (UNC) path"),
            PathErr::DriveRelative => write!(f, "drive-relative path"),
            PathErr::RootRelative => write!(f, "root-relative path"),
            PathErr::Outside => write!(f, "path outside the workspace"),
            PathErr::Ads => write!(f, "alternate data stream"),
            PathErr::Device(c) => write!(f, "reserved device name '{c}'"),
            PathErr::TrailingDotSpace(c) => write!(f, "component ends with dot or space '{c}'"),
            PathErr::ShortName(c) => write!(f, "8.3 short name '{c}'"),
            PathErr::Escapes => write!(f, "'..' escapes the workspace"),
            PathErr::Empty => write!(f, "empty path"),
        }
    }
}

const DEVICES: &[&str] = &["con", "prn", "aux", "nul", "conin$", "conout$", "clock$"];

pub fn is_device_name(comp: &str) -> bool {
    // the stem before the first dot, trailing spaces/dots ignored (Win32 strips them)
    let stem = comp.split('.').next().unwrap_or("").trim_end_matches([' ', '.']).to_lowercase();
    if DEVICES.contains(&stem.as_str()) { return true; }
    for p in ["com", "lpt"] {
        if let Some(rest) = stem.strip_prefix(p) {
            let mut cs = rest.chars();
            if let (Some(c), None) = (cs.next(), cs.next()) {
                if c.is_ascii_digit() || matches!(c, '\u{b9}' | '\u{b2}' | '\u{b3}') { return true; }
            }
        }
    }
    false
}

/// `~` followed by a digit (`PROGRA~1`): a possible 8.3 alias.
pub fn looks_short_name(comp: &str) -> bool {
    let b = comp.as_bytes();
    b.windows(2).any(|w| w[0] == b'~' && w[1].is_ascii_digit())
}

/// Normalise a model-supplied path. `root` is the canonical workspace root (absolute,
/// `/`-separated on Unix, `C:\..` on Windows). `exists` answers whether a relative path
/// exists (used for the 8.3 rule: an existing `~1` name is resolved by the caller with the
/// handle check; a new one is refused).
pub fn normalize(raw: &str, root: &str, exists: &dyn Fn(&RelPath) -> bool) -> Result<RelPath, PathErr> {
    if raw.is_empty() { return Err(PathErr::Empty); }
    if raw.chars().any(|c| c == '\0' || c.is_control()) { return Err(PathErr::Control); }
    let s = raw.replace('\\', "/");
    if s.starts_with("//?/") || s.starts_with("//./") || s.starts_with("/??/") { return Err(PathErr::DevicePrefix); }
    if s.starts_with("//") { return Err(PathErr::Unc); }
    let mut body: &str = &s;
    let root_n = root.replace('\\', "/");
    let root_n = root_n.trim_end_matches('/');
    // drive forms
    let bb = s.as_bytes();
    if bb.len() >= 2 && bb[0].is_ascii_alphabetic() && bb[1] == b':' {
        if bb.len() == 2 || bb[2] != b'/' { return Err(PathErr::DriveRelative); }
        body = strip_root(&s, root_n).ok_or(PathErr::Outside)?;
    } else if s.starts_with('/') {
        // absolute: allowed only inside the workspace (component-wise, case-sensitive on Unix)
        if cfg!(windows) { return Err(PathErr::RootRelative); }
        body = strip_root(&s, root_n).ok_or(PathErr::Outside)?;
    } else if s.starts_with('~') && (s.len() == 1 || bb[1] == b'/') {
        return Err(PathErr::Outside);
    }
    if body.contains(':') { return Err(PathErr::Ads); }
    let mut out: Vec<String> = Vec::new();
    for c in body.split('/') {
        if c.is_empty() || c == "." { continue; }
        if c == ".." {
            if out.pop().is_none() { return Err(PathErr::Escapes); }
            continue;
        }
        if c.ends_with('.') || c.ends_with(' ') { return Err(PathErr::TrailingDotSpace(c.into())); }
        if is_device_name(c) { return Err(PathErr::Device(c.into())); }
        out.push(c.to_string());
        if looks_short_name(c) && !exists(&RelPath(out.clone())) { return Err(PathErr::ShortName(c.into())); }
    }
    Ok(RelPath(out))
}

fn strip_root<'a>(s: &'a str, root: &str) -> Option<&'a str> {
    let eq = |a: &str, b: &str| if cfg!(any(windows, target_os = "macos")) { a.eq_ignore_ascii_case(b) } else { a == b };
    if s.len() < root.len() || !s.is_char_boundary(root.len()) || !eq(&s[..root.len()], root) { return None; }
    let rest = &s[root.len()..];
    if rest.is_empty() { return Some(""); }
    rest.strip_prefix('/')
}

#[cfg(test)]
mod tests {
    use super::*;
    fn n(p: &str) -> Result<String, PathErr> { normalize(p, "/ws/proj", &|_| false).map(|r| r.as_string()) }
    #[test]
    fn basics() {
        assert_eq!(n("src/a.rs").unwrap(), "src/a.rs");
        assert_eq!(n("./src//b/../a.rs").unwrap(), "src/a.rs");
        assert_eq!(n("src\\a.rs").unwrap(), "src/a.rs");
        #[cfg(not(windows))]
        {
            assert_eq!(n("/ws/proj/src").unwrap(), "src");
            assert_eq!(n("/ws/projX/src"), Err(PathErr::Outside));
            assert_eq!(n("/etc/passwd"), Err(PathErr::Outside));
        }
        #[cfg(windows)]
        {
            // a leading `/` is relative to the current drive on Windows: always refused
            assert_eq!(n("/ws/proj/src"), Err(PathErr::RootRelative));
            assert_eq!(n("/etc/passwd"), Err(PathErr::RootRelative));
            let w = |p: &str| normalize(p, "C:\\ws\\proj", &|_| false).map(|r| r.as_string());
            assert_eq!(w("C:\\ws\\proj\\src").unwrap(), "src");
            assert_eq!(w("c:/WS/proj/src").unwrap(), "src");
            assert_eq!(w("C:\\ws\\projX\\src"), Err(PathErr::Outside));
            assert_eq!(w("D:\\ws\\proj\\src"), Err(PathErr::Outside));
        }
        assert_eq!(n("../x"), Err(PathErr::Escapes));
        assert_eq!(n("a/../../x"), Err(PathErr::Escapes));
        assert_eq!(n("~/x"), Err(PathErr::Outside));
    }
}
