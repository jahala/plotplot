//! Which checkout a session stands in, and where a path it names falls in that checkout.
//!
//! A session's working directory moves: an agent that ran `cd src` sends `src/` as its `cwd`
//! and still means the repository above it. So the top of the checkout is looked up from the
//! directory, and every path is judged against that top.

use std::path::{Component, Path, PathBuf};

use crate::harness::Payload;

/// The top of a checkout, and the directory inside it that relative paths are spelled from.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Checkout {
    top: PathBuf,
    cwd: PathBuf,
}

/// Where a path falls: in the checkout, relative to its top, or outside it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum RepoPath {
    /// Inside, relative to the top, forward-slash separated, never absolute.
    Inside(String),
    /// Outside. The value is never recorded, only that it was outside.
    Outside,
}

impl Checkout {
    /// The checkout `cwd` stands in: the nearest directory at or above it that holds `.git`,
    /// a directory in a clone and a file in a worktree. A directory under no checkout is its
    /// own top.
    ///
    /// The top keeps the spelling `cwd` came in, so a path the same session spells through the
    /// same symlink still falls inside.
    pub fn around(cwd: &Path) -> Checkout {
        let cwd = normal(cwd);
        let top = cwd
            .ancestors()
            .find(|directory| directory.join(".git").exists())
            .unwrap_or(&cwd)
            .to_path_buf();
        Checkout { top, cwd }
    }

    /// The checkout this payload's session stands in, or the planted repository when the
    /// payload names no directory of its own.
    pub fn of(planted: &Path, payload: &Payload) -> Checkout {
        match &payload.cwd {
            Some(cwd) => Checkout::around(cwd),
            None => Checkout::at(planted),
        }
    }

    /// A checkout whose top is already known, seen from its top.
    pub fn at(top: &Path) -> Checkout {
        Checkout {
            top: normal(top),
            cwd: normal(top),
        }
    }

    /// The top of the checkout.
    pub fn top(&self) -> &Path {
        &self.top
    }

    /// Where `raw` falls. Pure: `..` is resolved in the spelling, never on disk.
    pub fn place(&self, raw: &str) -> RepoPath {
        let path = normal(&self.cwd.join(raw));
        let Ok(relative) = path.strip_prefix(&self.top) else {
            return RepoPath::Outside;
        };
        let parts: Vec<_> = relative
            .components()
            .map(|part| part.as_os_str().to_string_lossy())
            .collect();
        if parts.is_empty() {
            RepoPath::Outside
        } else {
            RepoPath::Inside(parts.join("/"))
        }
    }
}

/// A path with its `.` and `..` steps taken. A `..` at the root of the tree stays there.
fn normal(path: &Path) -> PathBuf {
    let mut taken = PathBuf::new();
    for step in path.components() {
        match step {
            Component::CurDir => {}
            Component::ParentDir => {
                taken.pop();
            }
            other => taken.push(other),
        }
    }
    taken
}

#[cfg(test)]
mod tests {
    use super::*;

    fn inside(path: &str) -> RepoPath {
        RepoPath::Inside(path.to_owned())
    }

    #[test]
    fn a_path_is_read_against_the_payloads_own_working_directory() {
        let base = Checkout::at(Path::new("/work/repo"));
        assert_eq!(base.place("/work/repo/src/lock.rs"), inside("src/lock.rs"));
        assert_eq!(base.place("./src/lock.rs"), inside("src/lock.rs"));
        assert_eq!(base.place("/etc/passwd"), RepoPath::Outside);
        assert_eq!(base.place("../outside.rs"), RepoPath::Outside);
        assert_eq!(base.place("/work/repo"), RepoPath::Outside);
    }

    #[test]
    fn a_path_is_placed_from_the_top_whatever_directory_it_is_spelled_from() {
        let checkout = Checkout {
            top: PathBuf::from("/work/repo"),
            cwd: PathBuf::from("/work/repo/src/deep"),
        };
        for (raw, placed) in [
            ("/work/repo/garden.lock", inside("garden.lock")),
            ("../../garden.lock", inside("garden.lock")),
            ("./lock.rs", inside("src/deep/lock.rs")),
            ("garden.lock", inside("src/deep/garden.lock")),
            ("/work/repo/src/../garden.lock", inside("garden.lock")),
            ("../../../elsewhere", RepoPath::Outside),
            ("/etc/passwd", RepoPath::Outside),
            ("/work/repository/garden.lock", RepoPath::Outside),
            ("/work/repo", RepoPath::Outside),
        ] {
            assert_eq!(checkout.place(raw), placed, "{raw}");
        }
    }

    #[test]
    fn the_top_is_the_nearest_directory_holding_dot_git() {
        let temp = tempfile::tempdir().expect("a temporary directory");
        let repository = temp.path().join("repo");
        let worktree = repository.join("trees/one");
        std::fs::create_dir_all(repository.join(".git")).expect("a clone's .git");
        std::fs::create_dir_all(repository.join("src/deep")).expect("a subdirectory");
        std::fs::create_dir_all(worktree.join("src")).expect("a worktree");
        std::fs::write(worktree.join(".git"), "gitdir: elsewhere\n").expect("a worktree's .git");

        assert_eq!(Checkout::around(&repository).top(), repository);
        assert_eq!(
            Checkout::around(&repository.join("src/deep")).top(),
            repository
        );
        assert_eq!(Checkout::around(&worktree.join("src")).top(), worktree);
    }

    #[test]
    fn a_directory_under_no_checkout_is_its_own_top() {
        assert_eq!(
            Checkout::around(Path::new("/no/such/place")).top(),
            Path::new("/no/such/place")
        );
    }
}
