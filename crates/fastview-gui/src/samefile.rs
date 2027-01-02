//! Whether two paths name one file, however they are spelled: in other letters, by short names, through a link, as a share of
//! this PC (`\\localhost\C$`) or a drive that stands for one.
//!
//! A path is followed to its end by the system, and where the texts differ still, two files of one name are the same when
//! their folders are: so is a file that is not there yet, or not any more. (Two hard links are two files here: a save replaces
//! one and leaves the other.)
//!
//! The disks of this PC are asked at once. A share or a network drive may not answer: it is asked on a thread of its own, all
//! there is to know of it in one question, and the window waits for it, [`WAIT`] at most for all the shares together. One that
//! has not answered is not asked again for [`SILENT`]; its files count as they are spelled. So while a tab is open from a share
//! that is gone, a Save As may stand for two seconds, once in half a minute.

use std::path::{Component, Path, PathBuf};
use std::sync::{mpsc, Mutex, PoisonError};
use std::time::{Duration, Instant};

const WAIT: Duration = Duration::from_secs(2);
const SILENT: Duration = Duration::from_secs(30);

/// The shares that have not answered, and when.
static SILENT_ONES: Mutex<Vec<(String, Instant)>> = Mutex::new(Vec::new());

/// The shares that never answer in a test.
#[cfg(test)]
pub static GONE: Mutex<Vec<String>> = Mutex::new(Vec::new());

/// Where a file is.
#[derive(Debug, Clone, PartialEq)]
pub struct Place {
    /// The path as it is given, and where the system says it leads, when it has answered; in small letters where the system
    /// tells none apart.
    typed: String,
    found: Option<String>,
    /// What tells its folder from all others, when that is there and its disk says so.
    folder: Option<(u64, u64)>,
}

impl Place {
    /// `path` as it is spelled.
    fn typed(path: &Path) -> Place {
        let whole = std::path::absolute(path).unwrap_or_else(|_| path.to_path_buf());
        Place { typed: small(&whole), found: None, folder: None }
    }

    /// The same, asked of the system.
    fn asked(path: &Path) -> Place {
        let full = crate::recfiles::full(path);
        Place { found: Some(small(&full)), folder: full.parent().and_then(identity), ..Place::typed(path) }
    }

    pub fn is(&self, other: &Place) -> bool {
        let texts = |p: &Place| [Some(p.typed.clone()), p.found.clone()].into_iter().flatten().collect::<Vec<_>>();
        let (ours, its) = (texts(self), texts(other));
        let name = |p: &Place| p.found.as_deref().and_then(|t| Path::new(t).file_name()).map(|n| n.to_os_string());
        ours.iter().any(|t| its.contains(t)) || self.folder.is_some() && self.folder == other.folder && name(self) == name(other)
    }
}

/// The places of each of `records`, record files all: the path itself, and of a `.cfg` or `.dat` the two that go together,
/// as they are there and as they are called.
pub fn places_of_records(records: &[PathBuf]) -> Vec<Vec<Place>> {
    fn named(p: &Path) -> Vec<PathBuf> {
        let two = p.extension().is_some_and(|e| e.eq_ignore_ascii_case("cfg") || e.eq_ignore_ascii_case("dat"));
        std::iter::once(p.to_path_buf()).chain(two.then(|| [p.with_extension("cfg"), p.with_extension("dat")]).into_iter().flatten()).collect()
    }
    let ask = |p: &PathBuf| {
        let mut all = named(p);
        if all.len() > 1 {
            all.extend(fvb_core::comtrade::sibling_paths(p).into_iter().flat_map(|(cfg, dat)| [cfg, dat]));
        }
        all.iter().map(|p| Place::asked(p)).collect()
    };
    all_soon(records, WAIT, ask, |p| named(p).iter().map(|p| Place::typed(p)).collect())
}

/// Whether two paths name the same file.
pub fn same_file(a: &Path, b: &Path) -> bool {
    let both = all_soon(&[a.to_path_buf(), b.to_path_buf()], WAIT, |p| Place::asked(p), |p| Place::typed(p));
    both[0].is(&both[1])
}

/// What `ask` says of `path`, which may be on a share that is gone; `None` when that has not answered in time.
pub fn soon<T: Send + 'static>(path: &Path, ask: impl Fn(&Path) -> T + Clone + Send + 'static) -> Option<T> {
    all_soon(&[path.to_path_buf()], WAIT, move |p| Some(ask(p)), |_| None).pop().flatten()
}

fn small(path: &Path) -> String {
    let text = plain(&path.to_string_lossy());
    if cfg!(windows) { text.to_lowercase() } else { text }
}

/// `path` without the prefix of the system's own spelling (`\\?\`, of a share `\\?\UNC\`).
fn plain(path: &str) -> String {
    if !cfg!(windows) {
        return path.to_string();
    }
    let share = path.get(..8).filter(|p| p.eq_ignore_ascii_case(r"\\?\UNC\")).map(|p| format!(r"\\{}", &path[p.len()..]));
    share.unwrap_or_else(|| path.strip_prefix(r"\\?\").unwrap_or(path).to_string())
}

/// The volume of `folder` and its number there; `None` when it is not there, and where a network disk has no such numbers.
fn identity(folder: &Path) -> Option<(u64, u64)> {
    #[cfg(windows)]
    let id = {
        use std::os::windows::fs::OpenOptionsExt;
        use std::os::windows::io::AsRawHandle;
        use windows_sys::Win32::Storage::FileSystem::{GetFileInformationByHandle, BY_HANDLE_FILE_INFORMATION, FILE_FLAG_BACKUP_SEMANTICS};
        // (A folder is opened with that flag only, for nothing but to ask about it.)
        let open = std::fs::OpenOptions::new().access_mode(0).custom_flags(FILE_FLAG_BACKUP_SEMANTICS).open(folder).ok()?;
        // SAFETY: the handle is open until after the call, which fills the structure given to it.
        let info = unsafe {
            let mut info: BY_HANDLE_FILE_INFORMATION = std::mem::zeroed();
            (GetFileInformationByHandle(open.as_raw_handle(), &mut info) != 0).then_some(info)?
        };
        (u64::from(info.dwVolumeSerialNumber), u64::from(info.nFileIndexHigh) << 32 | u64::from(info.nFileIndexLow))
    };
    #[cfg(unix)]
    let id = {
        use std::os::unix::fs::MetadataExt;
        let m = std::fs::metadata(folder).ok()?;
        (m.dev(), m.ino())
    };
    told_apart(id)
}

/// A number of 0 is none: every folder of such a disk has it.
fn told_apart(id: (u64, u64)) -> Option<(u64, u64)> {
    Some(id).filter(|id| id.1 != 0)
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
        let text = plain(&p.as_os_str().to_string_lossy()).to_lowercase();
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

/// What `ask` says of each of `paths`, in their order; `else_` of one on a share that does not say it within `wait`, all the
/// shares together. Each share has one question for all its paths, the disks of this PC are asked here and at once.
fn all_soon<T: Send + 'static>(paths: &[PathBuf], wait: Duration, ask: impl Fn(&PathBuf) -> T + Clone + Send + 'static, else_: impl Fn(&PathBuf) -> T) -> Vec<T> {
    let silent = || SILENT_ONES.lock().unwrap_or_else(PoisonError::into_inner);
    let mut out: Vec<Option<T>> = paths.iter().map(|_| None).collect();
    let mut shares: Vec<(String, Vec<(usize, PathBuf)>)> = Vec::new();
    for (i, p) in paths.iter().enumerate() {
        match share_of(p) {
            None => out[i] = Some(ask(p)),
            Some(share) => match shares.iter_mut().find(|s| s.0 == share) {
                Some(s) => s.1.push((i, p.clone())),
                None => shares.push((share, vec![(i, p.clone())])),
            },
        }
    }
    if !shares.is_empty() {
        silent().retain(|(_, since)| since.elapsed() < SILENT);
        let known: Vec<String> = silent().iter().map(|s| s.0.clone()).collect();
        shares.retain(|s| !known.contains(&s.0));
    }
    let (tx, rx) = mpsc::channel();
    let until = Instant::now() + wait;
    let mut asked: Vec<String> = Vec::new();
    for (share, paths) in shares {
        let (tx, ask, name) = (tx.clone(), ask.clone(), share.clone());
        let run = move || {
            #[cfg(test)]
            if GONE.lock().unwrap_or_else(PoisonError::into_inner).contains(&name) {
                return std::thread::sleep(Duration::from_secs(60));
            }
            let said = paths.iter().map(|(i, p)| (*i, ask(p))).collect::<Vec<_>>();
            let _ = tx.send((name, said));
        };
        if std::thread::Builder::new().name("path".into()).spawn(run).is_ok() {
            asked.push(share);
        }
    }
    while !asked.is_empty() {
        let Ok((share, said)) = rx.recv_timeout(until.saturating_duration_since(Instant::now())) else { break };
        asked.retain(|s| *s != share);
        for (i, x) in said {
            out[i] = Some(x);
        }
    }
    silent().extend(asked.into_iter().map(|s| (s, Instant::now())));
    out.into_iter().zip(paths).map(|(x, p)| x.unwrap_or_else(|| else_(p))).collect()
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;

    /// A path on the share `name` of a PC that there is not, or (elsewhere than on Windows) in such a folder.
    pub(crate) fn on_a_share(name: &str, file: &str) -> PathBuf {
        if cfg!(windows) { PathBuf::from(format!(r"\\{name}\share\folder\{file}")) } else { PathBuf::from(format!("/{name}/{file}")) }
    }

    /// Shares that do not answer are waited for together and once, not each time; the disks of this PC are not waited for.
    #[test]
    fn silent_shares_are_waited_for_once() {
        let dir = tempfile::tempdir().unwrap();
        std::fs::write(dir.path().join("rec.cfg"), "x").unwrap();
        let gone: Vec<PathBuf> = (0..4).map(|n| on_a_share(&format!("gone-{n}"), "rec.cfg")).collect();
        GONE.lock().unwrap().extend(gone.iter().map(|p| share_of(p).unwrap()));
        let records: Vec<PathBuf> = gone.iter().cloned().chain([dir.path().join("rec.cfg")]).collect();
        let start = Instant::now();
        let first = places_of_records(&records);
        assert!(start.elapsed() < WAIT + Duration::from_secs(3), "{:?}", start.elapsed());
        let start = Instant::now();
        for _ in 0..50 {
            assert_eq!(places_of_records(&records), first);
        }
        assert!(start.elapsed() < Duration::from_secs(3), "{:?}", start.elapsed());
        assert!(first[..4].iter().flatten().all(|p| p.found.is_none()));
        if cfg!(windows) {
            assert!(first[4].iter().all(|p| p.found.is_some()), "this PC's disk");
        }
        // As it is spelled, which is enough for one that is spelled so again.
        assert!(same_file(&gone[0], &gone[0]) && !same_file(&gone[0], &gone[1]));
    }

    /// One whose share has answered before and does not now is known still, by what has been typed.
    #[test]
    fn a_place_is_known_by_either_text() {
        let before = Place { typed: "z:/rec.cfg".into(), found: Some("//pc/share/rec.cfg".into()), folder: Some((1, 2)) };
        let now = Place { found: None, folder: None, ..before.clone() };
        let other = Place { typed: "//pc/share/rec.cfg".into(), ..now.clone() };
        assert!(before.is(&now) && now.is(&before) && before.is(&other) && !now.is(&other));
    }

    /// The system's own spelling of a path is the usual one with a prefix, of a share with another.
    #[cfg(windows)]
    #[test]
    fn the_systems_prefix_is_no_part_of_a_path() {
        for (long, plain) in [(r"\\?\UNC\Pc\share\rec.cfg", r"\\pc\share\rec.cfg"), (r"\\?\C:\in\rec.cfg", r"c:\in\rec.cfg")] {
            assert_eq!(small(Path::new(long)), plain);
            assert!(Place::typed(Path::new(long)).is(&Place::typed(Path::new(plain))), "{long}");
            assert_eq!(share_of(Path::new(long)), share_of(Path::new(plain)));
        }
    }

    /// A disk that gives every folder the number 0 tells none apart by it.
    #[test]
    fn a_number_of_zero_is_no_proof() {
        assert_eq!((told_apart((7, 0)), told_apart((0, 5)), told_apart((7, 5))), (None, Some((0, 5)), Some((7, 5))));
        let on = |folder: &str, id| Place { typed: format!("{folder}/rec.cfg"), found: Some(format!("{folder}/rec.cfg")), folder: told_apart(id) };
        assert!(!on("a", (7, 0)).is(&on("b", (7, 0))) && on("a", (7, 5)).is(&on("b", (7, 5))));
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
