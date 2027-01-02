//! Whether two paths name one file, however they are spelled: in other letters, by short names, through a link, as a share of
//! this PC (`\\localhost\C$`) or a drive that stands for one.
//!
//! A path is followed to its end by the system, and where the texts differ still, two files of one name are the same when
//! their folders are: so is a file that is not there yet, or not any more. (Two hard links are two files here: a save replaces
//! one and leaves the other.)
//!
//! A network that does not answer does not hold the window: what is asked of it is asked on a thread of its own and waited for
//! [`WAIT`] at most. Then the path counts as it is spelled, and for [`SILENT`] that share is not asked again.

use std::path::{Component, Path, PathBuf};
use std::sync::{mpsc, Mutex, PoisonError};
use std::time::{Duration, Instant};

const WAIT: Duration = Duration::from_secs(2);
const SILENT: Duration = Duration::from_secs(30);

/// The shares that have not answered, and when.
static SILENT_ONES: Mutex<Vec<(String, Instant)>> = Mutex::new(Vec::new());

/// Where a file is.
#[derive(Debug, Clone)]
pub struct Place {
    path: PathBuf,
    /// Its text, in small letters where the system tells none apart.
    text: String,
    /// What answers for it, when that is no disk of this PC ([`share_of`]), and whether it has.
    share: Option<String>,
    reached: bool,
}

impl Place {
    pub fn of(path: &Path) -> Place {
        let share = share_of(path);
        let asked = path.to_path_buf();
        let found = soon(share.as_deref(), WAIT, move || crate::recfiles::full(&asked));
        let reached = found.is_some();
        let path = found.unwrap_or_else(|| std::path::absolute(path).unwrap_or_else(|_| path.to_path_buf()));
        let text = path.to_string_lossy().into_owned();
        Place { text: if cfg!(windows) { text.to_lowercase() } else { text }, path, share, reached }
    }

    pub fn is(&self, other: &Place) -> bool {
        if self.text == other.text {
            return true;
        }
        let name = |p: &Place| Path::new(&p.text).file_name().map(|n| n.to_os_string());
        let (Some(a), Some(b)) = (self.path.parent(), other.path.parent()) else { return false };
        if !self.reached || !other.reached || name(self) != name(other) {
            return false;
        }
        let (a, b) = (a.to_path_buf(), b.to_path_buf());
        let share = self.share.as_deref().or(other.share.as_deref());
        soon(share, WAIT, move || same_file::is_same_file(a, b).unwrap_or(false)).unwrap_or(false)
    }
}

/// Whether two paths name the same file.
pub fn same_file(a: &Path, b: &Path) -> bool {
    Place::of(a).is(&Place::of(b))
}

/// What answers for `path` when it may be slow to: its share or its network drive; on other systems, which do not say what a
/// folder is on, the folder.
fn share_of(path: &Path) -> Option<String> {
    #[cfg(windows)]
    {
        use std::os::windows::ffi::OsStrExt;
        use std::path::Prefix;
        let whole = std::path::absolute(path).ok()?;
        let Some(Component::Prefix(p)) = whole.components().next() else { return None };
        let text = p.as_os_str().to_string_lossy().to_lowercase();
        match p.kind() {
            Prefix::UNC(..) | Prefix::VerbatimUNC(..) => Some(text),
            Prefix::Disk(d) | Prefix::VerbatimDisk(d) => {
                let root: Vec<u16> = std::ffi::OsString::from(format!("{}:\\", char::from(d))).encode_wide().chain([0]).collect();
                // SAFETY: a text with its end, which outlives the call; it only looks the drive's kind up.
                let kind = unsafe { windows_sys::Win32::Storage::FileSystem::GetDriveTypeW(root.as_ptr()) };
                const REMOTE: u32 = 4;
                (kind == REMOTE).then_some(text)
            }
            _ => None,
        }
    }
    #[cfg(not(windows))]
    {
        let folder = path.components().take_while(|c| !matches!(c, Component::CurDir)).collect::<PathBuf>();
        Some(folder.parent()?.to_string_lossy().into_owned())
    }
}

/// What `ask` says, asked at once of a disk of this PC (`share`: `None`); of a share within `wait`, else `None`.
fn soon<T: Send + 'static>(share: Option<&str>, wait: Duration, ask: impl FnOnce() -> T + Send + 'static) -> Option<T> {
    let Some(share) = share else { return Some(ask()) };
    let silent = || SILENT_ONES.lock().unwrap_or_else(PoisonError::into_inner);
    silent().retain(|(_, since)| since.elapsed() < SILENT);
    if silent().iter().any(|(s, _)| s == share) {
        return None;
    }
    let (tx, rx) = mpsc::channel();
    std::thread::Builder::new().name("path".into()).spawn(move || tx.send(ask())).ok()?;
    let said = rx.recv_timeout(wait).ok();
    if said.is_none() {
        silent().push((share.to_string(), Instant::now()));
    }
    said
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A share that does not answer is waited for once, not each time, and the others are asked still.
    #[test]
    fn a_silent_share_is_waited_for_once() {
        let slow = || std::thread::sleep(Duration::from_secs(20));
        let start = Instant::now();
        let wait = Duration::from_millis(100);
        for _ in 0..50 {
            assert_eq!(soon(Some("a silent one"), wait, slow), None);
        }
        assert!(start.elapsed() < Duration::from_secs(4), "{:?}", start.elapsed());
        assert_eq!(soon(Some("another"), Duration::from_secs(20), || 5), Some(5));
        assert_eq!(soon(None, wait, || 6), Some(6));
    }

    /// A file by the share of its disk, there or not there yet; another of its name in another folder, and another name.
    #[cfg(windows)]
    #[test]
    fn a_file_is_known_by_a_share_of_this_pc() {
        let dir = tempfile::tempdir().unwrap();
        std::fs::create_dir(dir.path().join("in")).unwrap();
        for f in ["rec.cfg", "other.cfg", "in/rec.cfg"] {
            std::fs::write(dir.path().join(f), f).unwrap();
        }
        let whole = std::fs::canonicalize(dir.path()).unwrap().to_string_lossy().trim_start_matches(r"\\?\").to_string();
        let (drive, rest) = whole.split_once(':').unwrap();
        let mut tried = 0;
        for host in ["localhost".to_string(), "127.0.0.1".into(), std::env::var("COMPUTERNAME").unwrap_or_default()] {
            let share = PathBuf::from(format!(r"\\{host}\{drive}$")).join(rest.trim_start_matches('\\'));
            if host.is_empty() || !share.join("rec.cfg").exists() {
                continue;
            }
            tried += 1;
            for f in ["rec.cfg", "not there.cfg"] {
                assert!(same_file(&dir.path().join(f), &share.join(f)), "{host}: {f}");
                assert!(same_file(&share.join(f.to_uppercase()), &dir.path().join(f)), "{host}: {f}");
            }
            for f in ["other.cfg", "in/rec.cfg", "in/not there.cfg"] {
                assert!(!same_file(&dir.path().join("rec.cfg"), &share.join(f)), "{host}: {f}");
            }
        }
        if tried == 0 {
            eprintln!("skipped: this PC does not share its drive {drive}$ with this user");
        }
    }
}
