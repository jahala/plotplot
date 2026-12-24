//! `garden.lock`, the pinned judges.
//!
//! A stamp's meaning depends on the judge's version, so the lock is what makes proof
//! reproducible. It is TOML at rest; the contracts' schema describes the JSON a conforming
//! TOML parser produces from it, so the stem parses the TOML to a JSON value, enforces the
//! schema on that value, and only then reads the model.

pub mod judges;

use std::collections::BTreeMap;
use std::io::Write;
use std::path::Path;
use std::sync::OnceLock;

use serde::{Deserialize, Serialize};
use serde_json::Value;

use crate::cli::LockFace;
use crate::error::{Error, Result, one_line};
use crate::fetch::{Fetch, Https};
use crate::lock::judges::{line, resolved, verify};
use crate::manifest::{GitInstall, compile};
use crate::{files, git, layout};

/// The contracts' lock schema, v1.3.0, embedded so the binary carries its own contract.
pub const LOCK_SCHEMA: &str = include_str!("../contracts/lock.schema.json");

/// How a refusal by the contracts opens, as opposed to a TOML syntax failure.
pub const SCHEMA_REFUSED: &str = "contracts/lock.schema.json refused it";

/// The lockfile a planted repository carries.
#[derive(Clone, Debug, Deserialize, Serialize, PartialEq, Eq)]
pub struct Lock {
    /// The season identity `contracts/identifiers.md` pins: `yyyy.mm`.
    pub season: String,
    pub judges: BTreeMap<String, Judge>,
    #[serde(flatten)]
    pub extra: BTreeMap<String, Value>,
}

/// One pinned judge, keyed in the lock by its `garden.json` name.
#[derive(Clone, Debug, Deserialize, Serialize, PartialEq, Eq)]
pub struct Judge {
    pub version: String,
    /// Present when the judge is resolved through npm rather than a checksummed binary.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub npm: Option<String>,
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub platforms: BTreeMap<String, Artifact>,
    /// Present when the judge is fetched by cloning at a pinned commit.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub git: Option<GitInstall>,
    #[serde(flatten)]
    pub extra: BTreeMap<String, Value>,
}

/// One platform's pinned artifact. The stem refuses to run bytes whose digest differs.
#[derive(Clone, Debug, Deserialize, Serialize, PartialEq, Eq)]
pub struct Artifact {
    pub url: String,
    /// Lowercase hex, 64 characters.
    pub sha256: String,
}

/// Read a `garden.lock`.
///
/// # Errors
///
/// [`Error::Toml`] when the text is not TOML, when the contracts' schema refuses the value
/// it produces, or when the stem cannot read the schema-valid value.
pub fn parse_lock(toml: &str) -> Result<Lock> {
    parse_lock_at(Path::new(layout::GARDEN_LOCK), toml)
}

/// Read a `garden.lock` that came from a known path, so a failure can name it.
///
/// # Errors
///
/// As [`parse_lock`], with `path` in the error.
pub fn parse_lock_at(path: &Path, toml: &str) -> Result<Lock> {
    let refuse = |message: String| Error::Toml {
        path: path.to_path_buf(),
        message,
    };

    let value: Value =
        toml::from_str(toml).map_err(|error| refuse(one_line(&error.to_string())))?;

    let validator = lock_validator().as_ref().map_err(|problem| {
        refuse(format!(
            "the embedded lock schema did not compile: {problem}"
        ))
    })?;
    if let Err(error) = validator.validate(&value) {
        let at = error.instance_path().to_string();
        let where_ = if at.is_empty() {
            String::new()
        } else {
            format!(" at {at}")
        };
        return Err(refuse(one_line(&format!(
            "{SCHEMA_REFUSED}{where_}: {error}"
        ))));
    }

    serde_json::from_value(value)
        .map_err(|error| refuse(one_line(&format!("the stem could not read it: {error}"))))
}

/// The lock at `root`, or `None` when the repository carries none.
///
/// # Errors
///
/// [`Error::Io`] when the file exists but cannot be read, and whatever [`parse_lock_at`]
/// refuses.
pub fn read_lock(root: &Path) -> Result<Option<Lock>> {
    let path = layout::garden_lock(root);
    let Some(toml) = files::read_if_present(&path)? else {
        return Ok(None);
    };
    parse_lock_at(&path, &toml).map(Some)
}

/// The lock `base` carries, read from git rather than the working tree, or `None` when that
/// commit carries none.
///
/// Over a range, the judges are the ones the base pins: a change that edits `garden.lock`
/// is judged by the lock it changes from, never by the lock it brings.
///
/// # Errors
///
/// [`Error::Git`] when git cannot read `base` as a commit or cannot show its lock, and
/// whatever [`parse_lock_at`] refuses.
pub fn read_base_lock(root: &Path, base: &str) -> Result<Option<Lock>> {
    let commit = git::text(
        root,
        &[
            "rev-parse",
            "--verify",
            "--quiet",
            &format!("{base}^{{commit}}"),
        ],
    )
    .map_err(|_| Error::Git {
        command: format!("git rev-parse --verify {base}"),
        stderr: "git cannot read it as a commit".to_owned(),
    })?;
    let blob = format!("{}:{}", commit.trim(), layout::GARDEN_LOCK);
    if !git::output(root, &["cat-file", "-e", &blob])?
        .status
        .success()
    {
        return Ok(None);
    }
    let toml = git::text(root, &["show", &blob])?;
    parse_lock_at(Path::new(&format!("{base}:{}", layout::GARDEN_LOCK)), &toml).map(Some)
}

/// The Rust target triple this binary was built for, as `build.rs` read it from cargo.
///
/// The lock keys its artifacts by this triple, so the judge that gets fetched is the one
/// built for the machine actually running.
pub fn platform() -> &'static str {
    env!("PLOTPLOT_TARGET")
}

/// The artifact a judge pins for `platform`, and the key it was found under.
///
/// The exact triple first. A stem built for a glibc Linux (`*-unknown-linux-gnu`) then
/// takes the musl sibling: every Linux artifact the garden publishes is a static musl
/// binary, which runs on a glibc system, and the fit runner (`scripts/fit/lib.sh`) names
/// Linux by the musl triple for the same reason. Nothing else is substituted: a different
/// architecture or operating system is a different machine.
pub fn artifact_for<'a>(judge: &'a Judge, platform: &str) -> Option<(&'a str, &'a Artifact)> {
    if let Some((key, artifact)) = judge.platforms.get_key_value(platform) {
        return Some((key.as_str(), artifact));
    }
    let musl = platform.strip_suffix("-unknown-linux-gnu")?;
    let sibling = format!("{musl}-unknown-linux-musl");
    judge
        .platforms
        .get_key_value(&sibling)
        .map(|(key, artifact)| (key.as_str(), artifact))
}

/// The compiled lock schema, built once.
fn lock_validator() -> &'static std::result::Result<jsonschema::Validator, String> {
    static VALIDATOR: OnceLock<std::result::Result<jsonschema::Validator, String>> =
        OnceLock::new();
    VALIDATOR.get_or_init(|| compile(LOCK_SCHEMA))
}

/// `plotplot lock <face>`: the lockfile wrapper as a command.
pub fn run(root: &Path, face: &LockFace, stdout: &mut dyn Write, stderr: &mut dyn Write) -> i32 {
    match face {
        LockFace::Verify { base } => verify_face(root, base.as_deref(), &Https, stdout, stderr),
    }
}

/// `plotplot lock verify`: one line per judge, exit 0 when every judge is resolved, 3 when
/// any is missing or mismatched, 1 when the run could not reach a verdict at all.
///
/// With a base, the lock is the one that commit carries, so the judges placed are the ones
/// a range is judged by (`plotplot check --base`).
///
/// The fetcher is a parameter so the face itself, and not only the resolving underneath it,
/// can be run against bytes a test supplies.
pub fn verify_face(
    root: &Path,
    base: Option<&str>,
    fetch: &dyn Fetch,
    stdout: &mut dyn Write,
    stderr: &mut dyn Write,
) -> i32 {
    let read = match base {
        Some(base) => read_base_lock(root, base),
        None => read_lock(root),
    };
    let lock = match read {
        Ok(Some(lock)) => lock,
        Ok(None) => {
            let missing = match base {
                Some(base) => format!("{base} carries no {}", layout::GARDEN_LOCK),
                None => format!("{} is not there", layout::garden_lock(root).display()),
            };
            let _ = writeln!(stderr, "{missing}, so there are no judges to verify");
            return 1;
        }
        Err(error) => {
            let _ = writeln!(stderr, "{error}");
            return 1;
        }
    };

    let reports = match verify(root, &lock, platform(), fetch) {
        Ok(reports) => reports,
        Err(error) => {
            let _ = writeln!(stderr, "{error}");
            return 1;
        }
    };

    for report in &reports {
        if let Err(error) = writeln!(stdout, "{}", line(report)) {
            let _ = writeln!(stderr, "stdout: {error}");
            return 1;
        }
    }

    if resolved(&reports) { 0 } else { 3 }
}

#[cfg(test)]
mod tests;

#[cfg(test)]
mod verify_tests;
