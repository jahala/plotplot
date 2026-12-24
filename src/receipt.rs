//! The receipt: what a session can say about itself the moment it ends, and what a commit
//! carries about what produced and verified it.
//!
//! [`drafting`] writes the first. `docs/plans/receipts.md` §4 puts it at the session-end event,
//! inside Claude Code's 1.5-second budget, so it writes counters and nothing else: no
//! network, no git, no model. The fields are §3's, and anything the payload cannot supply is
//! `null` rather than an estimate. The second is sealed here: [`attestation`] builds the
//! statement from the drafts and the [`evidence`], and [`notes`] keeps it on the commit as a
//! git note.
//!
//! Ordering the dispatcher owes the draft: on the session-end event the draft must be written
//! before [`crate::friction::emit`], because emit prunes the session's friction state and the
//! tool counts and the summary digest come from it. When the state is already gone the draft
//! is still written, with no counts and no digest, which is the documented empty case.

pub mod attestation;
pub mod drafting;
pub mod evidence;
pub mod notes;

use std::collections::BTreeMap;
use std::fs;
use std::io::Write;
use std::path::{Path, PathBuf};

use crate::cli::{ReceiptArgs, ReceiptFace, SealArgs, ShowArgs, VerifyArgs};
use crate::clock::{Now, SystemClock};
use crate::error::{Error, Result, one_line};
use crate::harness::parse_payload;
use crate::receipt::attestation::{
    Statement, Verification, fold, note_text, same_but_for_the_moment, split_note, statement,
};
use crate::receipt::drafting::{Draft, draft};
use crate::receipt::evidence::{changed_files, stamps, weeder_verification};
use crate::receipt::notes::{
    commit_of, commits, read_note, short_of, subject_name, tree_of, write_note,
};
use crate::{files, layout};

/// `plotplot receipt <face>`: from arguments and stdin to an exit code.
///
/// `draft` is the only face that reads stdin, and the only one that writes nothing on
/// stdout: it is registered as a hook entry in every bundle, and a vendor reads a hook's
/// stdout as an answer, so the only thing it says is its code.
pub fn run(
    root: &Path,
    args: &ReceiptArgs,
    stdin: &str,
    stdout: &mut dyn Write,
    stderr: &mut dyn Write,
) -> i32 {
    match &args.face {
        ReceiptFace::Draft(arg) => {
            let written =
                parse_payload(arg.harness, stdin).and_then(|payload| draft(root, &payload));
            match written {
                Ok(_) => 0,
                Err(error) => {
                    let _ = writeln!(stderr, "{error}");
                    1
                }
            }
        }
        ReceiptFace::Seal(arg) => run_seal(root, arg, stdout, stderr),
        ReceiptFace::Verify(arg) => run_verify(root, arg, stdout, stderr),
        ReceiptFace::Show(arg) => run_show(root, arg, stdout, stderr),
    }
}

/// Every commit in the range carries a receipt, and every receipt is the one git re-derives.
pub const VERIFIED: i32 = 0;
/// Some commit carries no receipt, or one that does not survive being recomputed.
pub const REFUSED: i32 = 3;
/// git could not say what a revision is, so nothing was judged.
pub const FAILED: i32 = 1;

/// What a seal did to the note that was already there, if any.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Sealed {
    /// The commit carried no receipt, and now carries one.
    Written,
    /// The statement is the one the note already holds, so nothing was written.
    Unchanged,
    /// The statement differs from the one the note held, and the note now holds this one.
    Replaced,
}

impl Sealed {
    /// The word `seal` prints after the commit.
    pub fn word(self) -> &'static str {
        match self {
            Sealed::Written => "sealed",
            Sealed::Unchanged => "unchanged",
            Sealed::Replaced => "replaced",
        }
    }
}

/// What one seal did, for the face to print.
#[derive(Clone, Debug, PartialEq)]
pub struct Seal {
    pub commit: String,
    pub short: String,
    pub outcome: Sealed,
    /// What was in the way of a fuller receipt, when something was: a pinned weeder that did
    /// not answer with SARIF. Said on stderr rather than guessed into the predicate.
    pub aside: Option<String>,
}

/// What `verify` found for one commit.
#[derive(Clone, Debug, PartialEq)]
pub enum Verdict {
    /// The note is there, and every digest in it is the one git and sha256 recompute.
    Ok,
    /// The commit carries no note on the receipts ref.
    Missing,
    /// The note is there and does not survive being recomputed.
    Invalid(String),
    /// The note is a v0 receipt, and the caller asked for a signature.
    Unsigned,
}

impl Verdict {
    /// The rest of the line `verify` prints after the short sha.
    pub fn line(&self) -> String {
        match self {
            Verdict::Ok => "receipt ok".to_owned(),
            Verdict::Missing => "no receipt".to_owned(),
            Verdict::Invalid(problem) => problem.clone(),
            Verdict::Unsigned => "unsigned (v0)".to_owned(),
        }
    }

    /// Whether this verdict lets the run exit 0.
    pub fn passes(&self) -> bool {
        matches!(self, Verdict::Ok)
    }
}

/// Every draft this commit's receipt folds in, by session, oldest name first.
///
/// Both the drafts waiting to be sealed and the drafts this same commit already sealed: the
/// second is what makes sealing a commit twice fold the same set and so say `unchanged`. A
/// session that drafted again after the seal shadows its own sealed copy, because the newer
/// draft is what that session now says about itself.
fn load_drafts(root: &Path, commit: &str) -> Result<Vec<(PathBuf, Draft)>> {
    let mut by_session: BTreeMap<String, PathBuf> = BTreeMap::new();
    for directory in [
        layout::receipt_sealed_dir(root, commit),
        layout::receipt_drafts_dir(root),
    ] {
        let entries = match fs::read_dir(&directory) {
            Ok(entries) => entries,
            Err(source) if source.kind() == std::io::ErrorKind::NotFound => continue,
            Err(source) => {
                return Err(Error::Io {
                    path: directory,
                    source,
                });
            }
        };
        for entry in entries.flatten() {
            let path = entry.path();
            if path.extension().is_some_and(|it| it == "json") {
                let name = path
                    .file_name()
                    .map(|it| it.to_string_lossy().into_owned())
                    .unwrap_or_default();
                by_session.insert(name, path);
            }
        }
    }

    let mut drafts = Vec::new();
    for path in by_session.into_values() {
        let bytes = fs::read(&path).map_err(Error::io(&path))?;
        let draft: Draft = serde_json::from_slice(&bytes).map_err(|source| Error::Json {
            path: Some(path.clone()),
            source,
        })?;
        drafts.push((path, draft));
    }
    Ok(drafts)
}

/// Move the drafts a receipt folded in under the commit that folded them, so the next commit
/// does not fold the same session's counts a second time.
fn put_away(root: &Path, commit: &str, folded: &[(PathBuf, Draft)]) -> Result<()> {
    let waiting = layout::receipt_drafts_dir(root);
    let sealed = layout::receipt_sealed_dir(root, commit);
    let mut made = false;
    for (path, _) in folded {
        if !path.starts_with(&waiting) {
            continue;
        }
        if !made {
            fs::create_dir_all(&sealed).map_err(Error::io(&sealed))?;
            made = true;
        }
        let Some(name) = path.file_name() else {
            continue;
        };
        fs::rename(path, sealed.join(name)).map_err(Error::io(path))?;
    }
    Ok(())
}

/// Seal one commit's receipt onto the receipts ref.
///
/// # Errors
///
/// [`Error::Git`] when git cannot resolve the revision or refuses the note, [`Error::Io`] or
/// [`Error::Json`] when a draft cannot be read, and [`Error::Receipt`] when the repository
/// has no canonical name to be the subject of a statement.
pub fn seal(root: &Path, rev: &str, now: &dyn Now) -> Result<Seal> {
    let commit = commit_of(root, rev)?;
    let tree = tree_of(root, &commit)?;
    let short = short_of(root, &commit)?;
    let name = subject_name(root, &short)?;

    let drafts = load_drafts(root, &commit)?;
    let folded = fold(&drafts.iter().map(|(_, it)| it.clone()).collect::<Vec<_>>());
    let changed = changed_files(root, &commit)?;
    let (weeder, aside) = weeder_verification(root, &commit);
    let verification = Verification {
        weeder,
        tend2: stamps(root, &commit)?,
        pleach: None,
        commands: Vec::new(),
    };

    let fresh = statement(
        &name,
        &commit,
        &tree,
        &now.rfc3339_utc(),
        folded,
        changed,
        verification,
    );

    let held = read_note(root, &commit)?.and_then(|note| readable(&note));
    let outcome = match held {
        Some(existing) if same_but_for_the_moment(&existing, &fresh) => Sealed::Unchanged,
        Some(_) => Sealed::Replaced,
        None => Sealed::Written,
    };
    if outcome != Sealed::Unchanged {
        write_note(root, &commit, &note_text(&fresh)?)?;
    }
    put_away(root, &commit, &drafts)?;

    Ok(Seal {
        commit,
        short,
        outcome,
        aside,
    })
}

/// The statement a note holds, when the note is one this stem could have written and its own
/// digest line is the digest of the bytes above it.
fn readable(note: &str) -> Option<Statement> {
    let (bytes, claimed) = split_note(note)?;
    if files::sha256(bytes.as_bytes()) != claimed {
        return None;
    }
    serde_json::from_str(bytes).ok()
}

/// What one commit's receipt is worth: read it, recompute every digest in it, and say.
///
/// # Errors
///
/// [`Error::Git`] when git could not answer, which is a failure to judge rather than a
/// judgement; the caller exits 1 on it and 3 on any verdict but [`Verdict::Ok`].
pub fn check(root: &Path, commit: &str, require_signed: bool) -> Result<Verdict> {
    let Some(note) = read_note(root, commit)? else {
        return Ok(Verdict::Missing);
    };
    let Some((bytes, claimed)) = split_note(&note) else {
        return Ok(Verdict::Invalid(
            "receipt malformed: its last line is not the statement's sha256".to_owned(),
        ));
    };

    let actual = files::sha256(bytes.as_bytes());
    if actual != claimed {
        return Ok(Verdict::Invalid(format!(
            "receipt digest mismatch: the note claims sha256 {claimed}, its statement hashes \
             to {actual}"
        )));
    }

    let statement: Statement = match serde_json::from_str(bytes) {
        Ok(statement) => statement,
        Err(problem) => {
            return Ok(Verdict::Invalid(format!(
                "receipt malformed: {}",
                one_line(&problem.to_string())
            )));
        }
    };
    let Some(subject) = statement.subject.first() else {
        return Ok(Verdict::Invalid(
            "receipt malformed: its statement names no subject".to_owned(),
        ));
    };

    let tree = tree_of(root, commit)?;
    if subject.digest.git_commit != commit {
        return Ok(Verdict::Invalid(format!(
            "receipt subject gitCommit is {}, git says {commit}",
            subject.digest.git_commit
        )));
    }
    if subject.digest.git_tree != tree {
        return Ok(Verdict::Invalid(format!(
            "receipt subject gitTree is {}, git says {tree}",
            subject.digest.git_tree
        )));
    }

    if require_signed {
        return Ok(Verdict::Unsigned);
    }
    Ok(Verdict::Ok)
}

/// The predicate one commit's receipt carries, for a person to read.
///
/// # Errors
///
/// [`Error::Git`] when git could not answer, and [`Error::Receipt`] when the commit carries
/// no receipt or one whose statement cannot be read.
pub fn show(root: &Path, rev: &str) -> Result<String> {
    let commit = commit_of(root, rev)?;
    let short = short_of(root, &commit)?;
    let refuse = |problem: String| Error::Receipt {
        commit: short.clone(),
        problem,
    };

    let Some(note) = read_note(root, &commit)? else {
        return Err(refuse("carries no receipt".to_owned()));
    };
    let Some((bytes, _)) = split_note(&note) else {
        return Err(refuse(
            "carries a note whose last line is not the statement's sha256".to_owned(),
        ));
    };
    let statement: Statement = serde_json::from_str(bytes).map_err(|source| {
        refuse(format!(
            "carries a note the stem cannot read as a statement: {}",
            one_line(&source.to_string())
        ))
    })?;

    let text = serde_json::to_string_pretty(&statement.predicate)
        .map_err(|source| Error::Json { path: None, source })?;
    Ok(format!("{text}\n"))
}

/// `plotplot receipt seal [--commit <rev>]`.
fn run_seal(root: &Path, args: &SealArgs, stdout: &mut dyn Write, stderr: &mut dyn Write) -> i32 {
    match seal(root, &args.commit, &SystemClock) {
        Ok(sealed) => {
            if let Some(aside) = &sealed.aside {
                let _ = writeln!(stderr, "{aside}");
            }
            match writeln!(stdout, "{} receipt {}", sealed.short, sealed.outcome.word()) {
                Ok(()) => VERIFIED,
                Err(error) => {
                    let _ = writeln!(stderr, "stdout: {error}");
                    FAILED
                }
            }
        }
        Err(error) => {
            let _ = writeln!(stderr, "{error}");
            FAILED
        }
    }
}

/// `plotplot receipt verify (<rev> | --range <a>..<b>) [--require-signed]`.
fn run_verify(
    root: &Path,
    args: &VerifyArgs,
    stdout: &mut dyn Write,
    stderr: &mut dyn Write,
) -> i32 {
    let commits = match commits(root, args.rev.as_deref(), args.range.as_deref()) {
        Ok(commits) => commits,
        Err(error) => {
            let _ = writeln!(stderr, "{error}");
            return FAILED;
        }
    };

    let mut code = VERIFIED;
    for commit in &commits {
        let short = match short_of(root, commit) {
            Ok(short) => short,
            Err(error) => {
                let _ = writeln!(stderr, "{error}");
                return FAILED;
            }
        };
        let verdict = match check(root, commit, args.require_signed) {
            Ok(verdict) => verdict,
            // A note the stem cannot read at all is a refusal like any other bad receipt;
            // only git failing to answer leaves the range unjudged.
            Err(Error::Receipt { problem, .. }) => Verdict::Invalid(problem),
            Err(error) => {
                let _ = writeln!(stderr, "{error}");
                return FAILED;
            }
        };
        if !verdict.passes() {
            code = REFUSED;
        }
        if let Err(error) = writeln!(stdout, "{short} {}", verdict.line()) {
            let _ = writeln!(stderr, "stdout: {error}");
            return FAILED;
        }
    }
    code
}

/// `plotplot receipt show <rev>`.
fn run_show(root: &Path, args: &ShowArgs, stdout: &mut dyn Write, stderr: &mut dyn Write) -> i32 {
    match show(root, &args.rev) {
        Ok(text) => match write!(stdout, "{text}") {
            Ok(()) => VERIFIED,
            Err(error) => {
                let _ = writeln!(stderr, "stdout: {error}");
                FAILED
            }
        },
        Err(error @ Error::Git { .. }) => {
            let _ = writeln!(stderr, "{error}");
            FAILED
        }
        Err(error) => {
            let _ = writeln!(stderr, "{error}");
            REFUSED
        }
    }
}

#[cfg(test)]
mod tests;
