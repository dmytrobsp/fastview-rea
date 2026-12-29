//! Writing the files of a record (`.cfg` with its `.dat`, `.cff`) so that a failure leaves the ones there as they were
//! (#537).

use std::io::{ErrorKind, Result, Write};
use std::path::{Path, PathBuf};

/// Writes `files`, all of them or none. Each is written whole to a temporary file in its folder first; then they take
/// the places in the order given, the files there before set aside until the last one is in, and put back when one
/// cannot be placed. So the disk has to hold the old and the new ones together, and the folder to take a new file.
/// A `.dat` goes before its `.cfg`: a `.cfg` is never there without samples.
///
/// A file replaced is a new one: it keeps its Unix permissions, not its owner, creation time, Windows attributes or an
/// access list of its own (it gets the folder's), and another hard link to it stays the old file. A symbolic link stays,
/// the file it points to is replaced.
pub fn write_all(files: &[(PathBuf, Vec<u8>)]) -> Result<()> {
    let mut new = Vec::new();
    for (file, bytes) in files {
        let file = std::fs::canonicalize(file).unwrap_or_else(|_| file.clone());
        // A rename asks for no right to write the file it replaces, a read-only one on Unix for instance.
        let old = match std::fs::OpenOptions::new().write(true).open(&file) {
            Ok(f) => Some(f.metadata()?.permissions()),
            Err(e) if e.kind() == ErrorKind::NotFound => None,
            Err(e) => return Err(e),
        };
        let mut t = beside(&file)?;
        t.write_all(bytes)?;
        t.as_file().sync_all()?;
        #[cfg(unix)]
        if let Some(p) = &old {
            // A file system without permissions refuses: nothing to keep there.
            let _ = t.as_file().set_permissions(p.clone());
        }
        new.push((t.into_temp_path(), file, old.is_some()));
    }
    let mut placed = Vec::new();
    let done = place(new, &mut placed);
    if done.is_err() {
        for (file, old) in placed.into_iter().rev() {
            match old {
                Some(old) if std::fs::rename(&old, &file).is_ok() => {}
                // It cannot go back: kept under its temporary name.
                Some(old) => drop(old.keep()),
                None => drop(std::fs::remove_file(&file)),
            }
        }
    }
    done
}

/// Moves the new files to their places; `placed` gets each place begun, with the file that was there.
fn place(new: Vec<(tempfile::TempPath, PathBuf, bool)>, placed: &mut Vec<(PathBuf, Option<tempfile::TempPath>)>) -> Result<()> {
    let last = new.len().saturating_sub(1);
    for (i, (t, file, there)) in new.into_iter().enumerate() {
        // The last one replaces the file there in one step: nothing after it can fail.
        if i < last {
            let old = match there {
                true => {
                    let old = beside(&file)?.into_temp_path();
                    std::fs::rename(&file, &old)?;
                    Some(old)
                }
                false => None,
            };
            placed.push((file.clone(), old));
        }
        t.persist(&file).map_err(|e| e.error)?;
    }
    Ok(())
}

/// A new temporary file in the folder of `file`, deleted when dropped.
fn beside(file: &Path) -> Result<tempfile::NamedTempFile> {
    let mut b = tempfile::Builder::new();
    #[cfg(unix)]
    b.permissions(std::os::unix::fs::PermissionsExt::from_mode(0o666)); // less the umask, as any new file
    b.prefix(".castor-").tempfile_in(file.parent().filter(|p| !p.as_os_str().is_empty()).unwrap_or(Path::new(".")))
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

    /// The `.cfg` is held open by a program that lets nobody replace it: the `.dat` already in place goes back, or goes
    /// when there was none.
    #[cfg(windows)]
    #[test]
    fn a_failed_replacement_puts_the_files_back() {
        use std::os::windows::fs::OpenOptionsExt;
        for old in [true, false] {
            let dir = tempfile::tempdir().unwrap();
            let files = pair(dir.path());
            if old {
                std::fs::write(&files[0].0, "old dat").unwrap();
            }
            std::fs::write(&files[1].0, "old cfg").unwrap();
            // Shared for reading and writing (1 | 2), not for deleting.
            let held = std::fs::OpenOptions::new().read(true).share_mode(3).open(&files[1].0).unwrap();
            assert!(write_all(&files).is_err());
            drop(held);
            assert_eq!(std::fs::read(&files[1].0).unwrap(), b"old cfg");
            assert_eq!(std::fs::read(&files[0].0).ok().as_deref(), old.then_some(&b"old dat"[..]));
            assert_eq!(names(dir.path()).len(), 1 + usize::from(old), "{:?}", names(dir.path()));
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
