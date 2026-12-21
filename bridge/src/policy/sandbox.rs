//! Handle-based workspace sandbox (spec §10.8.2 step 3–6).
//! Every file operation goes through a `cap_std::fs::Dir` opened on the workspace root:
//! cap-std refuses any resolution (symlink, `..`) that leaves the root. After opening, the
//! *handle's* final path is read back (macOS `F_GETPATH`, Linux `/proc/self/fd`, Windows
//! `GetFinalPathNameByHandleW`) and checked component-wise against the root; all later I/O
//! uses that same handle.
use super::pathnorm::{self, PathErr, RelPath};
use cap_fs_ext::{FollowSymlinks, OpenOptionsFollowExt};
use cap_std::ambient_authority;
use cap_std::fs::{Dir, OpenOptions};
use sha2::{Digest, Sha256};
use std::io::{Read, Write};
use std::path::{Path, PathBuf};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct FileId { pub dev: u64, pub ino: u64 }

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FileMeta { pub id: FileId, pub size: u64, pub mtime_ns: i128, pub nlink: u64, pub sha256: [u8; 32] }

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum SbErr { Path(PathErr), Escape(String), NotFound, IsDir, Symlink, HardLink(u64), Changed, DeniedRoot(String), Io(String) }
impl std::fmt::Display for SbErr {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            SbErr::Path(e) => write!(f, "{e}"),
            SbErr::Escape(p) => write!(f, "resolves outside the workspace ({p})"),
            SbErr::NotFound => write!(f, "not found"),
            SbErr::IsDir => write!(f, "is a directory"),
            SbErr::Symlink => write!(f, "target is a link"),
            SbErr::HardLink(n) => write!(f, "file has {n} hard links"),
            SbErr::Changed => write!(f, "file changed since approval"),
            SbErr::DeniedRoot(r) => write!(f, "workspace root not allowed: {r}"),
            SbErr::Io(e) => write!(f, "{e}"),
        }
    }
}
impl From<PathErr> for SbErr { fn from(e: PathErr) -> Self { SbErr::Path(e) } }
fn io(e: std::io::Error) -> SbErr {
    match e.kind() {
        std::io::ErrorKind::NotFound => SbErr::NotFound,
        std::io::ErrorKind::PermissionDenied if e.to_string().contains("outside") => SbErr::Escape(e.to_string()),
        _ => {
            let s = e.to_string();
            // cap-std reports sandbox escapes as PermissionDenied / "a path led outside of the filesystem"
            if s.contains("outside") || s.contains("escape") { SbErr::Escape(s) } else { SbErr::Io(s) }
        }
    }
}

pub struct Workspace { pub root: PathBuf, root_str: String, dir: Dir, root_id: FileId }

impl Workspace {
    /// Register a workspace root. `app_dirs` are this app's data/config/audit folders: the
    /// root may be neither one of them nor an ancestor of one.
    pub fn open(path: &Path, app_dirs: &[PathBuf]) -> Result<Self, SbErr> {
        let root = canon(path).map_err(io)?;
        deny_root(&root, app_dirs)?;
        let dir = Dir::open_ambient_dir(&root, ambient_authority()).map_err(io)?;
        let root_id = dir_id(&dir)?;
        Ok(Workspace { root_str: root.to_string_lossy().into_owned(), root, dir, root_id })
    }

    /// Root swapped since registration (junction/rename attack on the root itself)?
    pub fn root_intact(&self) -> bool {
        Dir::open_ambient_dir(&self.root, ambient_authority()).ok().and_then(|d| dir_id(&d).ok()) == Some(self.root_id)
    }

    pub fn normalize(&self, raw: &str) -> Result<RelPath, SbErr> {
        Ok(pathnorm::normalize(raw, &self.root_str, &|r: &RelPath| self.dir.exists(r.as_string()))?)
    }

    fn check_final(&self, p: &Path) -> Result<(), SbErr> {
        if under(&self.root, p) { Ok(()) } else { Err(SbErr::Escape(p.to_string_lossy().into_owned())) }
    }

    /// Open a file for reading and verify the handle. Returns the std handle.
    pub fn open_read(&self, rel: &RelPath) -> Result<(std::fs::File, FileMeta), SbErr> {
        if rel.is_root() { return Err(SbErr::IsDir); }
        let f = self.dir.open(rel.as_string()).map_err(io)?.into_std();
        let fp = final_path(&f)?;
        self.check_final(&fp)?;
        let md = f.metadata().map_err(io)?;
        if md.is_dir() { return Err(SbErr::IsDir); }
        let mut f2 = &f;
        let mut buf = vec![];
        f2.read_to_end(&mut buf).map_err(io)?;
        let meta = meta_of(&f, &md, &buf)?;
        Ok((f, meta))
    }

    /// Read whole file (bounded by `max`); returns bytes and meta.
    pub fn read(&self, rel: &RelPath, max: u64) -> Result<(Vec<u8>, FileMeta), SbErr> {
        if rel.is_root() { return Err(SbErr::IsDir); }
        let f = self.dir.open(rel.as_string()).map_err(io)?.into_std();
        self.check_final(&final_path(&f)?)?;
        let md = f.metadata().map_err(io)?;
        if md.is_dir() { return Err(SbErr::IsDir); }
        if md.len() > max { return Err(SbErr::Io(format!("file too large ({} bytes, limit {max})", md.len()))); }
        let mut buf = Vec::with_capacity(md.len() as usize);
        (&f).read_to_end(&mut buf).map_err(io)?;
        let m = meta_of(&f, &md, &buf)?;
        Ok((buf, m))
    }

    /// Current meta of an existing file without following a final symlink. None = absent.
    pub fn stat(&self, rel: &RelPath) -> Result<Option<FileMeta>, SbErr> {
        match self.dir.symlink_metadata(rel.as_string()) {
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(None),
            Err(e) => return Err(io(e)),
            Ok(m) if m.file_type().is_symlink() => return Err(SbErr::Symlink),
            Ok(m) if m.is_dir() => return Err(SbErr::IsDir),
            Ok(_) => {}
        }
        let (_, m) = self.read(rel, u64::MAX)?;
        Ok(Some(m))
    }

    /// Verified directory handle for a relative dir (cwd of run_command). Returns its final path.
    pub fn verify_dir(&self, rel: &RelPath) -> Result<PathBuf, SbErr> {
        let d = if rel.is_root() { self.dir.try_clone().map_err(io)? } else { self.dir.open_dir(rel.as_string()).map_err(io)? };
        let p = dir_final_path(&d)?;
        self.check_final(&p)?;
        Ok(p)
    }

    pub fn exists(&self, rel: &RelPath) -> bool { self.dir.exists(rel.as_string()) }

    /// Atomic write (spec §10.8.2 step 4): refuses links and hard-linked files, checks the
    /// base hash just before replacing, writes `.<name>.lbaw.tmp` in the verified parent
    /// and renames inside that parent.
    pub fn write_atomic(&self, rel: &RelPath, bytes: &[u8], base: Option<[u8; 32]>, expect_id: Option<FileId>) -> Result<FileMeta, SbErr> {
        let name = rel.file_name().ok_or(SbErr::IsDir)?.to_string();
        let parent = rel.parent();
        if !parent.is_root() { self.dir.create_dir_all(parent.as_string()).map_err(io)?; }
        let pdir = if parent.is_root() { self.dir.try_clone().map_err(io)? } else { self.dir.open_dir(parent.as_string()).map_err(io)? };
        self.check_final(&dir_final_path(&pdir)?)?;
        // existing target: no links, single hard link, unchanged since approval
        match pdir.symlink_metadata(&name) {
            Ok(m) if m.file_type().is_symlink() => return Err(SbErr::Symlink),
            Ok(m) if m.is_dir() => return Err(SbErr::IsDir),
            Ok(_) => {
                let mut oo = OpenOptions::new(); oo.read(true); oo.follow(FollowSymlinks::No);
                let f = pdir.open_with(&name, &oo).map_err(io)?.into_std();
                let md = f.metadata().map_err(io)?;
                let mut cur = vec![]; (&f).read_to_end(&mut cur).map_err(io)?;
                let m = meta_of(&f, &md, &cur)?;
                if m.nlink > 1 { return Err(SbErr::HardLink(m.nlink)); }
                if let Some(b) = base { if b != m.sha256 { return Err(SbErr::Changed); } }
                if let Some(id) = expect_id { if id != m.id { return Err(SbErr::Changed); } }
            }
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => { if base.is_some() { return Err(SbErr::Changed); } }
            Err(e) => return Err(io(e)),
        }
        let tmp = format!(".{name}.lbaw.tmp");
        {
            let mut oo = OpenOptions::new(); oo.write(true).create(true).truncate(true); oo.follow(FollowSymlinks::No);
            let mut f = pdir.open_with(&tmp, &oo).map_err(io)?;
            f.write_all(bytes).map_err(io)?;
            f.sync_all().map_err(io)?;
        }
        pdir.rename(&tmp, &pdir, &name).map_err(io)?;
        let mut oo = OpenOptions::new(); oo.read(true); oo.follow(FollowSymlinks::No);
        let f = pdir.open_with(&name, &oo).map_err(io)?.into_std();
        let md = f.metadata().map_err(io)?;
        meta_of(&f, &md, bytes)
    }

    pub fn remove_file(&self, rel: &RelPath) -> Result<(), SbErr> { self.dir.remove_file(rel.as_string()).map_err(io) }

    /// Directory walk that never follows links. Yields (relative path, is_dir, depth).
    pub fn walk(&self, base: &RelPath, max_depth: usize, include_hidden: bool) -> Result<Vec<(String, bool)>, SbErr> {
        let ign = self.gitignore();
        let mut out = vec![];
        let start = if base.is_root() { self.dir.try_clone().map_err(io)? } else { self.dir.open_dir(base.as_string()).map_err(io)? };
        self.check_final(&dir_final_path(&start)?)?;
        let mut stack = vec![(start, base.as_string(), 1usize)];
        while let Some((d, prefix, depth)) = stack.pop() {
            let mut ents: Vec<_> = d.entries().map_err(io)?.filter_map(|e| e.ok()).collect();
            ents.sort_by_key(|e| e.file_name());
            for e in ents {
                let name = e.file_name().to_string_lossy().into_owned();
                if !include_hidden && name.starts_with('.') { continue; }
                let ft = match e.file_type() { Ok(t) => t, Err(_) => continue };
                if ft.is_symlink() { continue; }
                let rel = if prefix == "." { name.clone() } else { format!("{prefix}/{name}") };
                if ign.as_ref().map(|g| g.is_match(&rel) || g.is_match(format!("{rel}/"))).unwrap_or(false) { continue; }
                out.push((rel.clone(), ft.is_dir()));
                if ft.is_dir() && depth < max_depth {
                    if let Ok(sd) = d.open_dir(&name) { stack.push((sd, rel, depth + 1)); }
                }
                if out.len() > 20_000 { return Ok(out); }
            }
        }
        Ok(out)
    }

    /// Minimal .gitignore support (root file only; `dir/`, `*.ext`, `/anchored`, plain names).
    fn gitignore(&self) -> Option<globset::GlobSet> {
        let s = self.dir.read_to_string(".gitignore").ok()?;
        let mut b = globset::GlobSetBuilder::new();
        for l in s.lines() {
            let l = l.trim();
            if l.is_empty() || l.starts_with('#') || l.starts_with('!') { continue; }
            let anchored = l.starts_with('/');
            let p = l.trim_start_matches('/').trim_end_matches('/');
            let pats = if anchored { vec![p.to_string(), format!("{p}/**")] } else { vec![p.to_string(), format!("**/{p}"), format!("{p}/**"), format!("**/{p}/**")] };
            for q in pats { if let Ok(g) = globset::Glob::new(&q) { b.add(g); } }
        }
        b.build().ok()
    }
}

/// Component-wise prefix check (case-insensitive on macOS/Windows default volumes).
pub fn under(root: &Path, p: &Path) -> bool {
    // Windows: `\\?\C:\x` and `C:\x` are the same path; compare without the verbatim prefix
    #[cfg(windows)]
    let (root, p) = (&win::strip_verbatim(&root.to_string_lossy()), &win::strip_verbatim(&p.to_string_lossy()));
    let rc: Vec<_> = root.components().collect();
    let pc: Vec<_> = p.components().collect();
    if pc.len() < rc.len() { return false; }
    rc.iter().zip(pc.iter()).all(|(a, b)| {
        let (a, b) = (a.as_os_str().to_string_lossy(), b.as_os_str().to_string_lossy());
        if cfg!(any(windows, target_os = "macos")) { a.to_lowercase() == b.to_lowercase() } else { a == b }
    })
}

fn deny_root(root: &Path, app_dirs: &[PathBuf]) -> Result<(), SbErr> {
    let deny = |why: &str| Err(SbErr::DeniedRoot(format!("{} ({why})", root.display())));
    if root.parent().is_none() { return deny("filesystem root"); }
    if let Some(h) = std::env::var_os("HOME").or_else(|| std::env::var_os("USERPROFILE")) {
        let h = canon(Path::new(&h)).unwrap_or_default();
        let same = |a: &Path, b: &Path| under(a, b) && under(b, a);
        if same(&h, root) { return deny("home folder itself"); }
        if same(root, &h.join("Library")) || same(root, &h.join("AppData")) { return deny("user library"); }
    }
    #[cfg(windows)]
    let sys: Vec<PathBuf> = {
        let mut v: Vec<PathBuf> = ["C:\\Windows", "C:\\Program Files", "C:\\Program Files (x86)", "C:\\ProgramData"].iter().map(PathBuf::from).collect();
        for k in ["SystemRoot", "ProgramFiles", "ProgramFiles(x86)", "ProgramData"] { if let Some(p) = std::env::var_os(k) { v.push(PathBuf::from(p)); } }
        v
    };
    #[cfg(not(windows))]
    let sys: Vec<PathBuf> = ["/System", "/usr", "/bin", "/sbin", "/etc", "/private/etc", "/Library", "/Applications", "/var", "/private/var", "/opt", "/dev", "/Volumes"].iter().map(PathBuf::from).collect();
    for s in &sys { if under(s, root) { return deny("system folder"); } }
    for a in app_dirs {
        let a = canon(a).unwrap_or_else(|_| a.clone());
        if under(&a, root) || under(root, &a) { return deny("app data folder or its ancestor"); }
    }
    let s = root.to_string_lossy();
    if s.starts_with("\\\\") || s.starts_with("//") { return deny("remote path"); }
    Ok(())
}

pub fn sha256(b: &[u8]) -> [u8; 32] { let mut h = Sha256::new(); h.update(b); h.finalize().into() }

/// `std::fs::canonicalize`, minus the Windows verbatim prefix (`\\?\C:\x` → `C:\x`,
/// `\\?\UNC\s\x` → `\\s\x`) so roots compare with `GetFinalPathNameByHandleW` output and
/// UNC roots are still recognised as remote.
fn canon(p: &Path) -> std::io::Result<PathBuf> {
    let c = std::fs::canonicalize(p)?;
    #[cfg(windows)]
    { Ok(win::strip_verbatim(&c.to_string_lossy())) }
    #[cfg(not(windows))]
    { Ok(c) }
}

fn meta_of(f: &std::fs::File, md: &std::fs::Metadata, bytes: &[u8]) -> Result<FileMeta, SbErr> {
    let mtime_ns = md.modified().ok().and_then(|t| t.duration_since(std::time::UNIX_EPOCH).ok()).map(|d| d.as_nanos() as i128).unwrap_or(0);
    let (id, nl) = id_nlink(f, md)?;
    Ok(FileMeta { id, size: md.len(), mtime_ns, nlink: nl, sha256: sha256(bytes) })
}

#[cfg(unix)]
fn id_nlink(_f: &std::fs::File, md: &std::fs::Metadata) -> Result<(FileId, u64), SbErr> {
    use std::os::unix::fs::MetadataExt;
    Ok((FileId { dev: md.dev(), ino: md.ino() }, md.nlink()))
}
/// Windows: `GetFileInformationByHandle` on the open handle (volume serial + 64-bit file
/// index, `nNumberOfLinks`). std's equivalents are still unstable.
#[cfg(windows)]
fn id_nlink(f: &std::fs::File, _md: &std::fs::Metadata) -> Result<(FileId, u64), SbErr> {
    use std::os::windows::io::AsRawHandle;
    win::info(f.as_raw_handle() as _)
}

#[cfg(unix)]
fn dir_id(d: &Dir) -> Result<FileId, SbErr> {
    use cap_std::fs::MetadataExt;
    let md = d.dir_metadata().map_err(io)?;
    Ok(FileId { dev: md.dev(), ino: md.ino() })
}
#[cfg(windows)]
fn dir_id(d: &Dir) -> Result<FileId, SbErr> {
    use std::os::windows::io::{AsHandle, AsRawHandle};
    Ok(win::info(d.as_handle().as_raw_handle() as _)?.0)
}

#[cfg(target_os = "macos")]
fn fd_path(fd: std::os::fd::RawFd) -> Result<PathBuf, SbErr> {
    let mut buf = vec![0u8; libc::PATH_MAX as usize + 1];
    // SAFETY: F_GETPATH writes at most MAXPATHLEN bytes into buf.
    let r = unsafe { libc::fcntl(fd, libc::F_GETPATH, buf.as_mut_ptr()) };
    if r == -1 { return Err(SbErr::Io(std::io::Error::last_os_error().to_string())); }
    let n = buf.iter().position(|&b| b == 0).unwrap_or(buf.len());
    use std::os::unix::ffi::OsStrExt;
    Ok(PathBuf::from(std::ffi::OsStr::from_bytes(&buf[..n])))
}
#[cfg(all(unix, not(target_os = "macos")))]
fn fd_path(fd: std::os::fd::RawFd) -> Result<PathBuf, SbErr> { std::fs::read_link(format!("/proc/self/fd/{fd}")).map_err(io) }

#[cfg(unix)]
pub fn final_path(f: &std::fs::File) -> Result<PathBuf, SbErr> { use std::os::fd::AsRawFd; fd_path(f.as_raw_fd()) }
#[cfg(unix)]
fn dir_final_path(d: &Dir) -> Result<PathBuf, SbErr> { use std::os::fd::{AsFd, AsRawFd}; fd_path(d.as_fd().as_raw_fd()) }

#[cfg(windows)]
pub fn final_path(f: &std::fs::File) -> Result<PathBuf, SbErr> { use std::os::windows::io::AsRawHandle; win::final_path(f.as_raw_handle() as _) }
#[cfg(windows)]
fn dir_final_path(d: &Dir) -> Result<PathBuf, SbErr> { use std::os::windows::io::{AsHandle, AsRawHandle}; win::final_path(d.as_handle().as_raw_handle() as _) }

#[cfg(windows)]
mod win {
    //! Windows handle queries (exercised by the Windows test run, docs/m7/windows-checklist.md W5).
    use super::{FileId, SbErr};
    use std::path::PathBuf;
    use windows_sys::Win32::Storage::FileSystem::{GetFileInformationByHandle, GetFinalPathNameByHandleW, BY_HANDLE_FILE_INFORMATION, FILE_NAME_NORMALIZED, VOLUME_NAME_DOS};
    pub fn strip_verbatim(s: &str) -> PathBuf {
        PathBuf::from(s.strip_prefix("\\\\?\\UNC\\").map(|r| format!("\\\\{r}")).unwrap_or_else(|| s.strip_prefix("\\\\?\\").unwrap_or(s).to_string()))
    }
    pub fn final_path(h: windows_sys::Win32::Foundation::HANDLE) -> Result<PathBuf, SbErr> {
        let mut buf = vec![0u16; 32768];
        let n = unsafe { GetFinalPathNameByHandleW(h, buf.as_mut_ptr(), buf.len() as u32, FILE_NAME_NORMALIZED | VOLUME_NAME_DOS) };
        if n == 0 || n as usize >= buf.len() { return Err(SbErr::Io(std::io::Error::last_os_error().to_string())); }
        Ok(strip_verbatim(&String::from_utf16_lossy(&buf[..n as usize])))
    }
    /// (volume serial + file index, number of links) of an open handle.
    pub fn info(h: windows_sys::Win32::Foundation::HANDLE) -> Result<(FileId, u64), SbErr> {
        // SAFETY: `h` is a live handle owned by the caller; `bi` is a plain out-struct.
        let mut bi: BY_HANDLE_FILE_INFORMATION = unsafe { std::mem::zeroed() };
        if unsafe { GetFileInformationByHandle(h, &mut bi) } == 0 { return Err(SbErr::Io(std::io::Error::last_os_error().to_string())); }
        let ino = (bi.nFileIndexHigh as u64) << 32 | bi.nFileIndexLow as u64;
        Ok((FileId { dev: bi.dwVolumeSerialNumber as u64, ino }, bi.nNumberOfLinks as u64))
    }
}
