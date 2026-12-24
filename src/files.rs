//! The file system, asked the few ways the stem asks it.
//!
//! Every failure names the path it happened at ([`Error::Io`]), and a file that is not there
//! is an answer rather than a failure wherever a caller may meet one.

use std::path::{Path, PathBuf};

use sha2::{Digest, Sha256};

use crate::error::{Error, Result};

/// What a read found, where a path that is not there is `None`.
fn if_present<T>(path: &Path, read: std::io::Result<T>) -> Result<Option<T>> {
    match read {
        Ok(found) => Ok(Some(found)),
        Err(source) if source.kind() == std::io::ErrorKind::NotFound => Ok(None),
        Err(source) => Err(Error::io(path)(source)),
    }
}

/// A file's text, or `None` when it is not there.
///
/// # Errors
///
/// [`Error::Io`] when the file exists and cannot be read as text.
pub fn read_if_present(path: &Path) -> Result<Option<String>> {
    if_present(path, std::fs::read_to_string(path))
}

/// A file's bytes, or `None` when it is not there.
///
/// # Errors
///
/// [`Error::Io`] when the file exists and cannot be read.
pub fn bytes_if_present(path: &Path) -> Result<Option<Vec<u8>>> {
    if_present(path, std::fs::read(path))
}

/// The paths in a directory, in name order. A directory that is not there has none.
///
/// # Errors
///
/// [`Error::Io`] when the directory exists and cannot be read.
pub fn entries(directory: &Path) -> Result<Vec<PathBuf>> {
    let Some(read) = if_present(directory, std::fs::read_dir(directory))? else {
        return Ok(Vec::new());
    };
    let mut paths = read
        .map(|entry| entry.map(|entry| entry.path()))
        .collect::<std::io::Result<Vec<_>>>()
        .map_err(Error::io(directory))?;
    paths.sort();
    Ok(paths)
}

/// Create a directory and every directory above it.
///
/// # Errors
///
/// [`Error::Io`] naming the directory.
pub fn make_dir(path: &Path) -> Result<()> {
    std::fs::create_dir_all(path).map_err(Error::io(path))
}

/// Create the directory a file goes into.
///
/// # Errors
///
/// [`Error::Io`] naming the directory.
pub fn make_parent(path: &Path) -> Result<()> {
    path.parent().map_or(Ok(()), make_dir)
}

/// Write a file, and the directories it needs.
///
/// # Errors
///
/// [`Error::Io`] naming the file or its directory.
pub fn write(path: &Path, bytes: impl AsRef<[u8]>) -> Result<()> {
    make_parent(path)?;
    std::fs::write(path, bytes).map_err(Error::io(path))
}

/// Write `bytes` to `path` when they are not already there, and say whether anything
/// changed.
///
/// This is the whole of idempotence: every file `init` and `install` write goes through it,
/// so a second run touches nothing and a tree hashed before and after a second run is the
/// same tree.
///
/// # Errors
///
/// [`Error::Io`] naming the file or its directory when it cannot be read, created or
/// written.
pub fn write_if_changed(path: &Path, bytes: &[u8]) -> Result<bool> {
    if bytes_if_present(path)?.as_deref() == Some(bytes) {
        return Ok(false);
    }
    write(path, bytes)?;
    Ok(true)
}

/// Copy `from` to `to` when their bytes differ, and leave `to` runnable either way.
///
/// # Errors
///
/// [`Error::Io`] naming the file that could not be read, written or made executable.
pub fn copy_if_changed(from: &Path, to: &Path) -> Result<bool> {
    let bytes = std::fs::read(from).map_err(Error::io(from))?;
    let changed = write_if_changed(to, &bytes)?;
    make_executable(to)?;
    Ok(changed)
}

/// Remove a file, when it is there.
///
/// # Errors
///
/// [`Error::Io`] when the file is there and cannot be removed.
pub fn remove(path: &Path) -> Result<()> {
    if_present(path, std::fs::remove_file(path)).map(|_| ())
}

/// Remove a directory the stem itself filled, when it is there.
///
/// # Errors
///
/// [`Error::Io`] when the directory is there and cannot be removed.
pub fn remove_dir(path: &Path) -> Result<()> {
    if_present(path, std::fs::remove_dir_all(path)).map(|_| ())
}

/// The sha256 of some bytes, as the lowercase hex every contract spells.
pub fn sha256(bytes: impl AsRef<[u8]>) -> String {
    hex::encode(Sha256::digest(bytes))
}

/// The first directory of `search_path` holding an executable called `name`.
pub fn find_on_path(name: &str, search_path: Option<&std::ffi::OsStr>) -> Option<PathBuf> {
    std::env::split_paths(search_path?)
        .map(|directory| directory.join(name))
        .find(|candidate| candidate.is_file() && is_executable(candidate))
}

/// Whether a file carries the bit that lets a harness, git or the dispatcher run it.
#[cfg(unix)]
pub fn is_executable(path: &Path) -> bool {
    use std::os::unix::fs::PermissionsExt;

    std::fs::metadata(path).is_ok_and(|meta| meta.permissions().mode() & 0o111 != 0)
}

/// A platform with no executable bit runs a file by its name alone.
#[cfg(not(unix))]
pub fn is_executable(path: &Path) -> bool {
    path.is_file()
}

/// Give a file the bit that lets a harness, git or the dispatcher run it.
///
/// # Errors
///
/// [`Error::Io`] naming the file whose permissions could not be read or set.
#[cfg(unix)]
pub fn make_executable(path: &Path) -> Result<()> {
    use std::os::unix::fs::PermissionsExt;

    let mut permissions = std::fs::metadata(path)
        .map_err(Error::io(path))?
        .permissions();
    permissions.set_mode(0o755);
    std::fs::set_permissions(path, permissions).map_err(Error::io(path))
}

/// On a platform with no executable bit the stem says it cannot make the file runnable,
/// rather than writing a bundle whose hooks will never fire or placing a judge nothing can
/// call.
#[cfg(not(unix))]
pub fn make_executable(path: &Path) -> Result<()> {
    Err(Error::io(path)(std::io::Error::new(
        std::io::ErrorKind::Unsupported,
        "this platform has no executable bit, so the stem cannot make this file runnable",
    )))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn what_is_not_there_is_an_answer_and_what_cannot_be_read_names_its_path() {
        let root = tempfile::tempdir().expect("a temp root");
        let absent = root.path().join("absent");
        assert_eq!(read_if_present(&absent).expect("an answer"), None);
        assert_eq!(bytes_if_present(&absent).expect("an answer"), None);
        assert!(entries(&absent).expect("an answer").is_empty());
        remove(&absent).expect("already gone");
        remove_dir(&absent).expect("already gone");

        let refused = read_if_present(root.path()).expect_err("a directory is not text");
        assert!(
            refused
                .to_string()
                .starts_with(&root.path().display().to_string()),
            "{refused}"
        );
    }

    #[test]
    fn a_second_write_of_the_same_bytes_changes_nothing() {
        let root = tempfile::tempdir().expect("a temp root");
        let path = root.path().join("a/b/file");
        assert!(write_if_changed(&path, b"one").expect("a write"));
        assert!(!write_if_changed(&path, b"one").expect("no write"));
        assert!(write_if_changed(&path, b"two").expect("a write"));
        assert_eq!(
            read_if_present(&path).expect("text").as_deref(),
            Some("two")
        );
    }

    #[test]
    fn entries_come_in_name_order() {
        let root = tempfile::tempdir().expect("a temp root");
        for name in ["b", "a", "c"] {
            write(&root.path().join(name), name).expect("a file");
        }
        let names: Vec<_> = entries(root.path())
            .expect("the entries")
            .iter()
            .filter_map(|path| path.file_name()?.to_str().map(str::to_owned))
            .collect();
        assert_eq!(names, ["a", "b", "c"]);
    }
}
