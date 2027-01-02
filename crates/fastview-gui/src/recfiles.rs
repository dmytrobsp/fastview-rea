//! Writing the files of a record (`.cfg` with its `.dat`, `.cff`) so that a failure leaves the ones there as they were
//! (#537).

use std::io::{Error, ErrorKind, Result, Write};
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};
use tempfile::TempPath;

/// How long another program (a virus scanner, an indexer) that holds a file is waited for: at the replacement, and
/// longer when an old file has to go back.
const REPLACE: Duration = Duration::from_millis(500);
const PUT_BACK: Duration = Duration::from_millis(2000);

#[cfg(test)]
thread_local! {
    /// The disk is full after so many bytes of a file, on this thread.
    pub static FULL_AFTER: std::cell::Cell<Option<usize>> = const { std::cell::Cell::new(None) };
}

/// Writes what a file holds, piece by piece.
pub type Writer<'a> = Box<dyn FnOnce(&mut dyn Write) -> Result<()> + 'a>;

/// What a file is to hold.
pub enum Content<'a> {
    Bytes(Vec<u8>),
    Written(Writer<'a>),
}

/// Where a file's bytes go; in a test the disk may be full ([`FULL_AFTER`]).
struct Disk<'a> {
    file: &'a mut dyn Write,
    #[cfg(test)]
    room: Option<usize>,
}

impl<'a> Disk<'a> {
    fn new(file: &'a mut dyn Write) -> Self {
        Disk {
            file,
            #[cfg(test)]
            room: FULL_AFTER.get(),
        }
    }
}

impl Write for Disk<'_> {
    fn write(&mut self, bytes: &[u8]) -> Result<usize> {
        #[cfg(test)]
        if let Some(room) = &mut self.room {
            if *room == 0 && !bytes.is_empty() {
                return Err(ErrorKind::StorageFull.into());
            }
            let n = self.file.write(&bytes[..bytes.len().min(*room)])?;
            *room -= n;
            return Ok(n);
        }
        self.file.write(bytes)
    }

    fn flush(&mut self) -> Result<()> {
        self.file.flush()
    }
}

/// Writes `files`, all of them or none ([`write_each`]).
pub fn write_all(files: &[(PathBuf, Vec<u8>)]) -> Result<()> {
    write_each(files.iter().map(|(p, b)| (p.clone(), Content::Written(Box::new(|out: &mut dyn Write| out.write_all(b))))).collect(), || Ok(()))
}

/// Writes `files`, all of them or none. Each is written whole to a temporary file in its folder first; then they take
/// the places in the order given, the files there before set aside until the last one is in, and put back when one
/// cannot be placed. So the disk has to hold the old and the new ones together, and the folder to take a new file.
/// A `.dat` goes before its `.cfg`: a `.cfg` is never there without samples. An old file that cannot go back stays
/// beside the record, and the error names it.
///
/// A file replaced is a new one: it keeps its Unix permissions, not its owner, creation time, Windows attributes or an
/// access list of its own (it gets the folder's), and another hard link to it stays the old file. A symbolic link stays,
/// the file it points to is replaced.
///
/// `place` is asked once, when all of them are written and before the first takes its place: an error from it leaves everything as
/// it was.
pub fn write_each(files: Vec<(PathBuf, Content)>, place: impl FnOnce() -> Result<()>) -> Result<()> {
    let mut new = Vec::new();
    for (file, content) in files {
        let file = full(&file);
        // A rename asks for no right to write the file it replaces, a read-only one on Unix for instance.
        let old = match std::fs::OpenOptions::new().write(true).open(&file) {
            Ok(f) => Some(f.metadata()?.permissions()),
            Err(e) if e.kind() == ErrorKind::NotFound => None,
            Err(e) => return Err(e),
        };
        let mut t = beside(&file, ".castor-")?;
        let mut out = std::io::BufWriter::with_capacity(1 << 18, Disk::new(&mut t));
        match content {
            Content::Bytes(b) => out.write_all(&b)?,
            Content::Written(write) => write(&mut out)?,
        }
        out.flush()?;
        drop(out);
        t.as_file().sync_all()?;
        #[cfg(unix)]
        if let Some(p) = &old {
            // A file system without permissions refuses: nothing to keep there.
            let _ = t.as_file().set_permissions(p.clone());
        }
        new.push((t.into_temp_path(), file, old.is_some()));
    }
    place()?;
    let mut placed = Vec::new();
    match put_in_place(new, &mut placed) {
        Ok(()) => {
            for old in placed.iter().filter_map(|(_, old)| old.as_ref()) {
                let _ = patiently(REPLACE, || std::fs::remove_file(old));
            }
            Ok(())
        }
        Err(e) => Err(put_back(placed, e, PUT_BACK)),
    }
}

/// Undoes what [`put_in_place`] had begun when it failed with `e`, waiting for `time` at most for each file another program holds;
/// returns the error to report, which names an old file that could not go back.
fn put_back(placed: Vec<(PathBuf, Option<PathBuf>)>, e: Error, time: Duration) -> Error {
    placed.into_iter().rev().fold(e, |e, (file, old)| match old {
        Some(old) => match patiently(time, || std::fs::rename(&old, &file)) {
            Ok(()) => e,
            Err(_) => {
                let name = |p: &Path| p.file_name().unwrap_or_default().to_string_lossy().into_owned();
                let args = [("error", e.to_string().into()), ("name", name(&file).into()), ("kept", name(&old).into())];
                Error::new(e.kind(), crate::i18n::tr_args("error-old-file-kept", &args))
            }
        },
        None => {
            let _ = patiently(time, || std::fs::remove_file(&file));
            e
        }
    })
}

/// Moves the new files to their places; `placed` gets each place begun, with where the file that was there is now: only
/// [`write_each`] deletes that one.
fn put_in_place(new: Vec<(TempPath, PathBuf, bool)>, placed: &mut Vec<(PathBuf, Option<PathBuf>)>) -> Result<()> {
    let last = new.len().saturating_sub(1);
    for (i, (t, file, there)) in new.into_iter().enumerate() {
        let set_aside = there && i < last;
        // The last one replaces the file there in one step: nothing after it can fail.
        if set_aside {
            let mut old = beside(&file, &old_prefix(&file))?.into_temp_path();
            patiently(REPLACE, || std::fs::rename(&file, &old))?;
            old.disable_cleanup(true);
            placed.push((file.clone(), Some(old.to_path_buf())));
        }
        // Not `persist`: it refuses to replace a file another program has open, however that one shares it. `keep` takes
        // the mark of a temporary file off.
        let t = t.keep().map_err(|e| e.error)?;
        if let Err(e) = patiently(REPLACE, || std::fs::rename(&t, &file)) {
            let _ = std::fs::remove_file(&t);
            return Err(e);
        }
        if !there {
            placed.push((file, None));
        }
    }
    Ok(())
}

/// Runs `f` until it succeeds, for `time` at most; elsewhere than on Windows once, as a file in use is no hindrance.
fn patiently(time: Duration, mut f: impl FnMut() -> Result<()>) -> Result<()> {
    let start = Instant::now();
    loop {
        match f() {
            Err(_) if cfg!(windows) && start.elapsed() < time => std::thread::sleep(Duration::from_millis(20)),
            r => return r,
        }
    }
}

/// `file` with its links followed, in the form that Windows takes at any length; one not there yet by its folder.
pub(crate) fn full(file: &Path) -> PathBuf {
    std::fs::canonicalize(file).unwrap_or_else(|_| match file.file_name() {
        Some(name) => std::fs::canonicalize(folder(file)).map_or_else(|_| file.to_path_buf(), |d| d.join(name)),
        None => file.to_path_buf(),
    })
}

fn folder(file: &Path) -> &Path {
    file.parent().filter(|p| !p.as_os_str().is_empty()).unwrap_or(Path::new("."))
}

/// What the name of `file` set aside begins with (`rec.dat.castor-old-`): it says what the file is should it stay there
/// after a crash. A name near the 255 bytes a file system takes is cut.
fn old_prefix(file: &Path) -> String {
    let name = file.file_name().unwrap_or_default().to_string_lossy();
    let end = (0..=name.len().min(200)).rev().find(|&i| name.is_char_boundary(i)).unwrap_or(0);
    format!("{}.castor-old-", &name[..end])
}

/// A new temporary file in the folder of `file`, deleted when dropped.
fn beside(file: &Path, prefix: &str) -> Result<tempfile::NamedTempFile> {
    let mut b = tempfile::Builder::new();
    #[cfg(unix)]
    b.permissions(std::os::unix::fs::PermissionsExt::from_mode(0o666)); // less the umask, as any new file
    b.prefix(prefix).tempfile_in(folder(file))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn names(dir: &Path) -> Vec<String> {
        let mut v: Vec<_> = std::fs::read_dir(dir).unwrap().map(|e| e.unwrap().file_name().into_string().unwrap()).collect();
        v.sort();
        v
    }

    fn pair(dir: &Path) -> [(PathBuf, Vec<u8>); 2] {
        [(dir.join("r.dat"), b"new dat".to_vec()), (dir.join("r.cfg"), b"new cfg".to_vec())]
    }

    /// New files, then over them; no temporary file is left.
    #[test]
    fn the_files_are_written_and_replaced() {
        let dir = tempfile::tempdir().unwrap();
        for old in [false, true] {
            if old {
                std::fs::write(dir.path().join("r.dat"), "a longer old dat").unwrap();
                std::fs::write(dir.path().join("r.cfg"), "a longer old cfg").unwrap();
            }
            write_all(&pair(dir.path())).unwrap();
            for (f, b) in pair(dir.path()) {
                assert_eq!(std::fs::read(f).unwrap(), b);
            }
            assert_eq!(names(dir.path()), ["r.cfg", "r.dat"]);
        }
    }

    /// The second file cannot be written: the first is not touched.
    #[test]
    fn a_failed_write_leaves_the_files_there() {
        let dir = tempfile::tempdir().unwrap();
        let mut files = pair(dir.path());
        std::fs::write(&files[0].0, "old dat").unwrap();
        files[1].0 = dir.path().join("no folder").join("r.cfg");
        assert!(write_all(&files).is_err());
        assert_eq!(std::fs::read(&files[0].0).unwrap(), b"old dat");
        assert_eq!(names(dir.path()), ["r.dat"]);
    }

    /// Opens `file` for reading as a scanner may: shared for reading and writing, not for deleting.
    #[cfg(windows)]
    fn hold(file: &Path) -> std::fs::File {
        use std::os::windows::fs::OpenOptionsExt;
        std::fs::OpenOptions::new().read(true).share_mode(3).open(file).unwrap()
    }

    /// The `.cfg` is held open by a program that lets nobody replace it: the `.dat` already in place goes back, or goes
    /// when there was none.
    #[cfg(windows)]
    #[test]
    fn a_failed_replacement_puts_the_files_back() {
        for old in [true, false] {
            let dir = tempfile::tempdir().unwrap();
            let files = pair(dir.path());
            if old {
                std::fs::write(&files[0].0, "old dat").unwrap();
            }
            std::fs::write(&files[1].0, "old cfg").unwrap();
            let held = hold(&files[1].0);
            assert!(write_all(&files).is_err());
            drop(held);
            assert_eq!(std::fs::read(&files[1].0).unwrap(), b"old cfg");
            assert_eq!(std::fs::read(&files[0].0).ok().as_deref(), old.then_some(&b"old dat"[..]));
            assert_eq!(names(dir.path()).len(), 1 + usize::from(old), "{:?}", names(dir.path()));
        }
    }

    /// Another program has the new `.dat` open when the old one is to go back: it goes back once that program is done,
    /// and otherwise it is kept, and the error names it.
    #[cfg(windows)]
    #[test]
    fn the_old_samples_are_put_back_or_named() {
        for released in [true, false] {
            let dir = tempfile::tempdir().unwrap();
            let (file, old) = (dir.path().join("r.dat"), dir.path().join("r.dat.castor-old-x"));
            std::fs::write(&file, "new dat").unwrap();
            std::fs::write(&old, "old dat").unwrap();
            let held = hold(&file);
            let refused = Error::new(ErrorKind::PermissionDenied, "refused");
            // The wait is far longer than the hold, or the hold outlives the wait: a busy machine changes nothing.
            let wait = if released { Duration::from_secs(60) } else { Duration::from_millis(100) };
            let (mut held, mut scanner) = (Some(held), None);
            if released {
                let held = held.take();
                scanner = Some(std::thread::spawn(move || {
                    std::thread::sleep(Duration::from_millis(700));
                    drop(held);
                }));
            }
            let error = put_back(vec![(file.clone(), Some(old.clone()))], refused, wait).to_string();
            if released {
                assert_eq!((std::fs::read(&file).unwrap(), names(dir.path())), (b"old dat".to_vec(), vec!["r.dat".to_string()]));
                assert_eq!(error, "refused");
            } else {
                assert_eq!((std::fs::read(&file).unwrap(), std::fs::read(&old).unwrap()), (b"new dat".to_vec(), b"old dat".to_vec()));
                assert!(["refused", "r.dat ", "r.dat.castor-old-x"].iter().all(|t| error.contains(t)), "{error}");
            }
            drop(held);
            if let Some(s) = scanner {
                s.join().unwrap();
            }
        }
    }

    /// A program that has the files open and shares them for everything does not stop the save.
    #[test]
    fn files_open_elsewhere_and_shared_are_replaced() {
        let dir = tempfile::tempdir().unwrap();
        let files = pair(dir.path());
        for (f, _) in &files {
            std::fs::write(f, "old").unwrap();
        }
        let _open: Vec<_> = files.iter().map(|(f, _)| std::fs::File::open(f).unwrap()).collect();
        write_all(&files).unwrap();
        for (f, b) in &files {
            assert_eq!(&std::fs::read(f).unwrap(), b);
        }
    }

    /// Paths longer than Windows' 260 characters, of Latin and other letters: new files, then over them. The temporary
    /// names are longer than the record's, so the lengths just below count too; and a file name near its own limit.
    #[test]
    fn long_paths_are_written() {
        let dir = tempfile::tempdir().unwrap();
        let root = std::fs::canonicalize(dir.path()).unwrap();
        let len = |p: &Path| p.to_str().unwrap().trim_start_matches(r"\\?\").chars().count();
        for letter in ["a", "ї"] {
            for n in [245, 250, 258, 262, 300] {
                // Folders of up to 60 letters that leave the place for a short file name.
                let mut at = root.join(format!("{n}"));
                while n - len(&at) - "/r.cfg".len() > 0 {
                    // Never a rest of one: a folder takes a separator and a letter at least.
                    let rest = n - len(&at) - "/r.cfg".len() - 1;
                    at.push(letter.repeat(if rest == 61 { 59 } else { rest.min(60) }));
                }
                std::fs::create_dir_all(&at).unwrap();
                // As the program has them: without the prefix `canonicalize` gives on Windows.
                let at = PathBuf::from(at.to_str().unwrap().trim_start_matches(r"\\?\"));
                let files = pair(&at);
                assert_eq!(len(&files[1].0), n);
                for round in ["new", "over"] {
                    write_all(&files).unwrap_or_else(|e| panic!("{letter} {n} {round}: {e}"));
                    for (f, b) in &files {
                        assert_eq!(&std::fs::read(f).unwrap(), b);
                    }
                    assert_eq!(names(&at).len(), 2);
                }
            }
        }
        // 245 bytes of name: the old file's temporary name has to be cut.
        let files = ["dat", "cfg"].map(|e| (dir.path().join(format!("{}.{e}", "a".repeat(241))), e.as_bytes().to_vec()));
        for _ in 0..2 {
            write_all(&files).unwrap();
        }
    }

    /// A replaced file keeps its permissions, and a link to it stays a link.
    #[cfg(unix)]
    #[test]
    fn permissions_and_a_link_are_kept() {
        use std::os::unix::fs::PermissionsExt;
        let dir = tempfile::tempdir().unwrap();
        let (real, link) = (dir.path().join("real.cff"), dir.path().join("r.cff"));
        std::fs::write(&real, "old").unwrap();
        std::fs::set_permissions(&real, PermissionsExt::from_mode(0o640)).unwrap();
        std::os::unix::fs::symlink(&real, &link).unwrap();
        write_all(&[(link.clone(), b"new".to_vec())]).unwrap();
        assert_eq!(std::fs::read(&real).unwrap(), b"new");
        assert_eq!(std::fs::metadata(&real).unwrap().permissions().mode() & 0o777, 0o640);
        assert!(std::fs::symlink_metadata(&link).unwrap().file_type().is_symlink());
    }
}
