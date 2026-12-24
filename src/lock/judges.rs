//! The judges a lock pins, placed under `.plotplot/`: whether the one there is the one
//! pinned, and fetching it when it is not.

use std::path::{Path, PathBuf};
use std::process::Command;

use serde_json::Value;

use crate::error::{Error, Result, one_line};
use crate::fetch::Fetch;
use crate::lock::{Judge, Lock, artifact_for};
use crate::manifest::GitInstall;
use crate::{files, git, layout, manifest};

/// Whether the judge placed under `.plotplot/` is the one `judge` pins: `None` when it is,
/// and what differs when it is not. Nothing is fetched, placed or changed.
///
/// The same evidence [`verify`] accepts as settled: the digest record beside an artifact,
/// the commit a clone stands on, the version npm installed.
///
/// # Errors
///
/// [`Error::Io`] when a record exists and cannot be read, [`Error::Git`] when a clone's
/// commit cannot be read, and whatever a cached manifest refuses.
pub fn pinned_as(root: &Path, name: &str, judge: &Judge, platform: &str) -> Result<Option<String>> {
    if !judge.platforms.is_empty() {
        let Some((_, artifact)) = artifact_for(judge, platform) else {
            return Ok(Some(format!("the lock pins no artifact for {platform}")));
        };
        let placed = cached_binary_name(root, name)?;
        if !layout::judge_binary(root, &placed).is_file() {
            return Ok(Some("no judge is placed".to_owned()));
        }
        return Ok(
            match files::read_if_present(&layout::judge_digest(root, &placed))? {
                Some(recorded) if recorded.trim() == artifact.sha256 => None,
                Some(recorded) => Some(format!(
                    "the judge placed is {}, and the lock pins {}",
                    recorded.trim(),
                    artifact.sha256
                )),
                None => Some("the judge placed carries no digest record".to_owned()),
            },
        );
    }
    if let Some(package) = &judge.npm {
        let path = npm_package(root, name, package).join("package.json");
        let Some(json) = files::read_if_present(&path)? else {
            return Ok(Some(format!("npm has installed no {package}")));
        };
        let document: Value = serde_json::from_str(&json).map_err(|source| Error::Json {
            path: Some(path.clone()),
            source,
        })?;
        let installed = document.get("version").and_then(Value::as_str);
        if installed != Some(judge.version.as_str()) {
            return Ok(Some(format!(
                "npm installed {package} {}, and the lock pins {}",
                installed.unwrap_or("of no version"),
                judge.version
            )));
        }
        let placed = layout::judge_binary(root, &cached_binary_name(root, name)?);
        return Ok((!placed.is_file()).then(|| "no judge is placed".to_owned()));
    }
    if let Some(git) = &judge.git {
        let artifact_dir = layout::bed_artifact(root, name);
        if !artifact_dir.join(".git").exists() {
            return Ok(Some("no clone is placed".to_owned()));
        }
        let head = git::text(&artifact_dir, &["rev-parse", "HEAD"])?;
        let head = head.trim();
        return Ok(if head == git.rev {
            None
        } else {
            Some(format!(
                "the clone stands on {head}, and the lock pins {}",
                git.rev
            ))
        });
    }
    Ok(Some(
        "the lock pins no artifact, npm package or clone for it".to_owned(),
    ))
}

/// What one judge turned out to be when `lock verify` looked at it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum JudgeState {
    /// Already on disk, out of the bytes the lock pins. Nothing was fetched.
    Verified,
    /// Fetched now; its digest matched the lock and it is placed. `manifest` says whether
    /// the artifact carried a `garden.json` to cache beside it.
    Fetched { manifest: bool },
    /// The lock pins nothing this machine can resolve, and the reason says what is absent.
    Missing(String),
    /// The bytes are not the bytes the lock pins. Nothing was written, nothing replaced.
    Mismatch { expected: String, actual: String },
}

/// One judge's line of `plotplot lock verify`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct JudgeReport {
    pub name: String,
    pub version: String,
    pub state: JudgeState,
}

/// How a line reads when the artifact's digest held but it carried no manifest.
pub const NO_MANIFEST: &str = "no manifest in artifact";

/// Resolve every judge the lock pins for `platform`, fetching what is not already there.
///
/// Judges are answered in name order, which is the order [`Lock::judges`] holds them in, so
/// the output of two runs on the same lock is comparable line by line.
///
/// A judge with `platforms` is resolved through them even when it also names an npm
/// package: the checksummed artifact is the stronger pin, and a platform it does not cover
/// is [`JudgeState::Missing`] rather than a quiet fall back to bytes nobody pinned.
///
/// The lock is the truth and this function never edits it: a digest that does not match
/// yields [`JudgeState::Mismatch`] with nothing fetched, written or replaced, and the caller
/// decides what to do about it.
///
/// # Errors
///
/// [`Error::Fetch`] when a url gave up no bytes, [`Error::Archive`] when an artifact could
/// not be unpacked or is in a format the stem does not unpack, [`Error::Io`] when a file
/// could not be read or written, [`Error::Bed`] when npm refused an install,
/// [`Error::Git`] when a clone or checkout failed, and whatever a `garden.json` inside an
/// artifact refuses.
pub fn verify(
    root: &Path,
    lock: &Lock,
    platform: &str,
    fetch: &dyn Fetch,
) -> Result<Vec<JudgeReport>> {
    let mut reports = Vec::with_capacity(lock.judges.len());
    for (name, judge) in &lock.judges {
        reports.push(JudgeReport {
            name: name.clone(),
            version: judge.version.clone(),
            state: judge_state(root, name, judge, platform, fetch)?,
        });
    }
    Ok(reports)
}

/// One judge's line: `<name> <version> <state>`.
pub fn line(report: &JudgeReport) -> String {
    let state = match &report.state {
        JudgeState::Verified => "verified".to_owned(),
        JudgeState::Fetched { manifest: true } => "fetched".to_owned(),
        JudgeState::Fetched { manifest: false } => format!("fetched, {NO_MANIFEST}"),
        JudgeState::Missing(reason) => format!("missing: {reason}"),
        JudgeState::Mismatch { expected, actual } => {
            format!("mismatch: expected {expected}, got {actual}")
        }
    };
    format!("{} {} {state}", report.name, report.version)
}

/// Whether every judge is one the stem may now run.
pub fn resolved(reports: &[JudgeReport]) -> bool {
    reports.iter().all(|report| {
        matches!(
            report.state,
            JudgeState::Verified | JudgeState::Fetched { .. }
        )
    })
}

/// The judge already placed when it is the one the lock pins, and otherwise the result of
/// fetching it the way the lock says.
///
/// A judge that is placed and is another one means the lock moved (a bump, a rollback): it
/// is stale, not suspect, and what the lock names now takes its place. Mismatch is what
/// fetched bytes earn when they are not the bytes the lock pins.
fn judge_state(
    root: &Path,
    name: &str,
    judge: &Judge,
    platform: &str,
    fetch: &dyn Fetch,
) -> Result<JudgeState> {
    if pinned_as(root, name, judge, platform)?.is_none() {
        return Ok(JudgeState::Verified);
    }
    if !judge.platforms.is_empty() {
        return from_artifact(root, name, judge, platform, fetch);
    }
    if let Some(package) = &judge.npm {
        return from_npm(root, name, judge, package);
    }
    if let Some(git) = &judge.git {
        return from_git(root, name, git);
    }
    // The contracts refuse such an entry, so this is only reachable from a `Lock` built in
    // memory. It is still answered rather than assumed away.
    Ok(JudgeState::Missing(
        "the lock pins no artifact, npm package or clone for it".to_owned(),
    ))
}

/// A judge pinned as a per-platform artifact with a digest: the reproducible case.
fn from_artifact(
    root: &Path,
    name: &str,
    judge: &Judge,
    platform: &str,
    fetch: &dyn Fetch,
) -> Result<JudgeState> {
    let Some((_, artifact)) = artifact_for(judge, platform) else {
        return Ok(JudgeState::Missing(format!(
            "the lock pins no artifact for {platform}"
        )));
    };

    let bytes = fetch.fetch(&artifact.url)?;
    let digest = files::sha256(&bytes);
    if digest != artifact.sha256 {
        return Ok(JudgeState::Mismatch {
            expected: artifact.sha256.clone(),
            actual: digest,
        });
    }

    // The unpacked tree is the stem's own cache of one artifact; a previous artifact's files
    // must not survive beside the new one's.
    let artifact_dir = layout::bed_artifact(root, name);
    files::remove_dir(&artifact_dir)?;
    unpack(&bytes, &artifact.url, &artifact_dir)?;
    place(root, name, &artifact_dir, &digest)
}

/// Copy the executable and the manifest out of an unpacked artifact into the planted tree.
fn place(root: &Path, name: &str, artifact_dir: &Path, digest: &str) -> Result<JudgeState> {
    let carried_at = artifact_dir.join(layout::GARDEN_JSON);
    let carried = files::read_if_present(&carried_at)?;
    let binary = match &carried {
        Some(json) => binary_named_by(&carried_at, json, name)?,
        None => name.to_owned(),
    };

    let source = artifact_dir.join(&binary);
    if !source.is_file() {
        return Err(Error::Archive {
            path: artifact_dir.to_path_buf(),
            problem: format!("carries no executable named {binary} at its root"),
        });
    }

    let placed = vacated(root, &binary)?;
    std::fs::copy(&source, &placed).map_err(Error::io(&placed))?;
    files::make_executable(&placed)?;
    files::write(&layout::judge_digest(root, &binary), format!("{digest}\n"))?;

    if let Some(json) = &carried {
        files::write(&layout::bed_manifest(root, name), json)?;
    }

    Ok(JudgeState::Fetched {
        manifest: carried.is_some(),
    })
}

/// A judge resolved through npm: install into a prefix of its own, then link its bin where
/// the dispatcher and the git hooks look for a judge.
fn from_npm(root: &Path, name: &str, judge: &Judge, package: &str) -> Result<JudgeState> {
    let prefix = layout::npm_prefix(root, name);
    files::make_dir(&prefix)?;
    let spec = format!("{package}@{}", judge.version);
    let output = Command::new("npm")
        .args(["install", "--prefix"])
        .arg(&prefix)
        // `--` so a package name that reads as an option is a package name and nothing else.
        .arg("--")
        .arg(&spec)
        .output()
        .map_err(|source| Error::Bed {
            bed: name.to_owned(),
            problem: format!("npm install could not be run: {source}"),
        })?;
    if !output.status.success() {
        return Err(Error::Bed {
            bed: name.to_owned(),
            problem: format!(
                "npm install {spec} exited {}: {}",
                exit_of(&output.status),
                one_line(&String::from_utf8_lossy(&output.stderr))
            ),
        });
    }
    place_npm(root, name, package)
}

/// Link the bin of an installed npm package where a judge is looked for, and cache the
/// manifest the package carries.
pub(super) fn place_npm(root: &Path, name: &str, package: &str) -> Result<JudgeState> {
    let package_root = npm_package(root, name, package);
    let carried_at = package_root.join(layout::GARDEN_JSON);
    let carried = files::read_if_present(&carried_at)?;
    let binary = match &carried {
        Some(json) => binary_named_by(&carried_at, json, name)?,
        None => name.to_owned(),
    };

    let target = npm_bin(&package_root, &binary, name)?;
    symlink(&target, &vacated(root, &binary)?)?;

    if let Some(json) = &carried {
        files::write(&layout::bed_manifest(root, name), json)?;
    }

    Ok(JudgeState::Fetched {
        manifest: carried.is_some(),
    })
}

/// Where npm puts `package` inside the prefix of the judge it is installed for.
fn npm_package(root: &Path, name: &str, package: &str) -> PathBuf {
    layout::npm_prefix(root, name)
        .join("node_modules")
        .join(package)
}

/// The file an installed npm package offers as `binary`, from its own `package.json`.
///
/// # Errors
///
/// [`Error::Bed`] when the package declares no bin, declares several and none of them is
/// the name the manifest asked for, or names a bin that is not on disk.
fn npm_bin(package_root: &Path, binary: &str, name: &str) -> Result<PathBuf> {
    let refuse = |problem: String| Error::Bed {
        bed: name.to_owned(),
        problem,
    };

    let path = package_root.join("package.json");
    let json = files::read_if_present(&path)?
        .ok_or_else(|| refuse(format!("npm installed no {}", path.display())))?;
    let document: Value = serde_json::from_str(&json).map_err(|source| Error::Json {
        path: Some(path.clone()),
        source,
    })?;

    let relative = match document.get("bin") {
        Some(Value::String(only)) => only.clone(),
        Some(Value::Object(bins)) => match bins.get(binary).and_then(Value::as_str) {
            Some(named) => named.to_owned(),
            None => match bins.iter().collect::<Vec<_>>().as_slice() {
                [(_, Value::String(only))] => only.clone(),
                _ => {
                    return Err(refuse(format!(
                        "its package.json declares no bin named {binary}"
                    )));
                }
            },
        },
        _ => return Err(refuse("its package.json declares no bin".to_owned())),
    };

    let bin = package_root.join(relative);
    if !bin.is_file() {
        return Err(refuse(format!(
            "its package.json names {} as a bin, and that file is not there",
            bin.display()
        )));
    }
    // An absolute target, because the link lives in .plotplot/bin/ and is followed from
    // whatever directory a hook happens to run in.
    std::fs::canonicalize(&bin).map_err(Error::io(&bin))
}

/// A judge pinned as a clone at a commit. There is no release artifact to checksum, so what
/// stands in for the digest is the commit the clone is standing on.
fn from_git(root: &Path, name: &str, git: &GitInstall) -> Result<JudgeState> {
    // The contracts already require a full commit sha, and this says so again where the
    // value is about to become an argument: a rev that could read as an option would make
    // git do something other than what the lock asked for.
    if git.rev.len() != 40 || !git.rev.chars().all(|c| c.is_ascii_hexdigit()) {
        return Err(Error::Git {
            command: format!("git checkout {}", git.rev),
            stderr: "the lock's rev is not a full commit sha, and the stem checks out nothing else"
                .to_owned(),
        });
    }

    // Cloned beside the clone it replaces and moved in once it stands on the pinned commit,
    // so a commit the repository does not carry, or a clone cut short, leaves the old one.
    let artifact_dir = layout::bed_artifact(root, name);
    let incoming = artifact_dir.with_extension("incoming");
    files::remove_dir(&incoming)?;
    files::make_parent(&incoming)?;
    let into = incoming.display().to_string();
    // `--` so a url that reads as an option is a url and nothing else.
    git::text(
        Path::new("."),
        &["clone", "--quiet", "--", git.url.as_str(), into.as_str()],
    )?;
    git::text(&incoming, &["checkout", "--quiet", "--detach", &git.rev])?;
    files::remove_dir(&artifact_dir)?;
    std::fs::rename(&incoming, &artifact_dir).map_err(Error::io(&artifact_dir))?;

    let carried_at = artifact_dir.join(layout::GARDEN_JSON);
    let carried = files::read_if_present(&carried_at)?;
    if let Some(json) = &carried {
        files::write(&layout::bed_manifest(root, name), json)?;
    }
    Ok(JudgeState::Fetched {
        manifest: carried.is_some(),
    })
}

/// Unpack a fetched artifact into `into`.
///
/// tar's own unpacker is what writes the files, and it refuses an entry whose path would
/// leave the destination, so a hostile tarball cannot write outside the planted tree.
///
/// # Errors
///
/// [`Error::Archive`] naming the url when the format is one the stem does not unpack or the
/// bytes are not the archive they claim to be, [`Error::Io`] when the destination cannot be
/// made.
pub(super) fn unpack(bytes: &[u8], url: &str, into: &Path) -> Result<()> {
    let refuse = |problem: String| Error::Archive {
        path: PathBuf::from(url),
        problem,
    };

    if url.ends_with(".zip") {
        return Err(refuse(
            "zip is not unpacked on this platform; the stem has no Windows target yet".to_owned(),
        ));
    }
    if !(url.ends_with(".tar.gz") || url.ends_with(".tgz")) {
        return Err(refuse(
            "the stem unpacks .tar.gz artifacts, and this url names none".to_owned(),
        ));
    }

    files::make_dir(into)?;
    tar::Archive::new(flate2::read::GzDecoder::new(bytes))
        .unpack(into)
        .map_err(|error| refuse(one_line(&error.to_string())))
}

/// The executable's file name a `garden.json` declares, falling back to the lock's key for
/// a bed that names neither a cli nor a binary name.
fn binary_named_by(path: &Path, json: &str, name: &str) -> Result<String> {
    let parsed = manifest::parse_manifest_at(Some(path), json)?;
    Ok(manifest::to_bed(&parsed)?
        .binary
        .unwrap_or_else(|| name.to_owned()))
}

/// What this judge is called under `.plotplot/bin/` according to what is already cached: its
/// manifest's binary name, or the lock's key when no manifest has been cached yet.
pub(super) fn cached_binary_name(root: &Path, name: &str) -> Result<String> {
    let path = layout::bed_manifest(root, name);
    match files::read_if_present(&path)? {
        Some(json) => binary_named_by(&path, &json, name),
        None => Ok(name.to_owned()),
    }
}

/// Where a judge named `binary` goes, with whatever was placed there before out of the way.
///
/// The judge before it may be a link into an npm prefix, which a copy would write through,
/// and its digest record says nothing about the judge to come.
fn vacated(root: &Path, binary: &str) -> Result<PathBuf> {
    let placed = layout::judge_binary(root, binary);
    files::make_parent(&placed)?;
    for path in [&placed, &layout::judge_digest(root, binary)] {
        files::remove(path)?;
    }
    Ok(placed)
}

/// The exit status of a process as a number, or the word for a signal that carried none.
fn exit_of(status: &std::process::ExitStatus) -> String {
    match status.code() {
        Some(code) => code.to_string(),
        None => "on a signal".to_owned(),
    }
}

#[cfg(unix)]
fn symlink(target: &Path, link: &Path) -> Result<()> {
    std::os::unix::fs::symlink(target, link).map_err(Error::io(link))
}

/// A platform without symlinks cannot be given one, and the stem says so rather than
/// leaving a judge nothing can call.
#[cfg(not(unix))]
fn symlink(_target: &Path, link: &Path) -> Result<()> {
    Err(Error::Io {
        path: link.to_path_buf(),
        source: std::io::Error::new(
            std::io::ErrorKind::Unsupported,
            "this platform has no symlinks, so the stem cannot place an npm-resolved judge",
        ),
    })
}
