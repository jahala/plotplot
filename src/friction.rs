//! The friction emitter: where the repository is hard, as one JSON line per event.
//!
//! The record shape, the envelope, the pinned kinds and the per-kind attributes are
//! `contracts/friction-profile.md`, exactly; `docs/plans/friction-ledger.md` §3 to §5 is the
//! reasoning. Nothing here asks a model anything and nothing here copies a field the profile
//! does not name: prompt text, tool output, file content and absolute home paths never reach
//! a record, because only the fields below are ever read.
//!
//! [`derive()`] is pure over its arguments, so it cannot read a clock; [`emit`] stamps the
//! records it produces with the clock it was given and appends them. That split is why a
//! record leaves `derive` with an empty `time`: the time is a side effect, and side effects
//! live at the edge.
//!
//! What a payload's tool ran and which paths it named is read by `tool` and `shell`, so this
//! face, `deny` and the receipt share one reading of a payload.

pub mod derivation;
pub mod record;

use std::fs;
use std::io::Write;
use std::path::Path;

use crate::checkout::Checkout;
use crate::cli::{FrictionArgs, FrictionFace};
use crate::clock::{Now, SystemClock, month_of};
use crate::error::{Error, Result};
use crate::friction::derivation::{SessionState, derive, derive_denied};
use crate::friction::record::Record;
use crate::harness::{Payload, parse_payload};
use crate::layout::session_file_name;
use crate::{files, layout};

impl<F: Fn() -> String> Now for F {
    fn rfc3339_utc(&self) -> String {
        self()
    }
}

/// Derive this payload's records, append them to the month's journal, and keep the session.
///
/// Returns the number of lines written. A payload with no session id writes nothing and
/// returns `Ok(0)`, because a record without `gen_ai.conversation.id` is not a record the
/// profile allows. The state file is pruned at the harness's session-end event, so
/// [`crate::receipt::drafting::draft`] must read it before this runs on that event.
pub fn emit(root: &Path, payload: &Payload, now: &dyn Now) -> Result<usize> {
    let Some(session) = payload.session_id.as_deref() else {
        return Ok(0);
    };
    let session = session_file_name(session)?;
    let time = now.rfc3339_utc();
    let month = month_of(&time)?;

    let state_path = layout::friction_state(root, session);
    let mut state = read_state(&state_path)?;
    let records = derive(&Checkout::of(root, payload), payload, &mut state);
    append(root, &records, &time, &month)?;

    if payload.event == payload.harness.session_end_event() {
        files::remove(&state_path)?;
    } else {
        write_state(&state_path, &state)?;
    }
    Ok(records.len())
}

/// Why nothing this payload did can reach the journal, when the payload is the reason.
///
/// [`emit`] answers `Ok(0)` for two very different payloads: one that earned no record
/// because nothing about it was friction, and one that could earn none at all because the
/// profile keys every record by `gen_ai.conversation.id` and the harness sent no
/// `session_id`. A count cannot tell those apart, so the second says so here and the
/// dispatcher's trail puts it on stderr. Nothing about the answer to the harness changes:
/// a ledger that cannot write is not a reason to stop an agent, but it is a reason to say
/// out loud that the ledger is missing this session.
pub fn unrecorded_reason(payload: &Payload) -> Option<String> {
    if payload.session_id.is_some() {
        return None;
    }
    Some(format!(
        "plotplot: the {} {} payload carries no session_id, so nothing it did reaches the \
         friction journal; every record the profile allows is keyed by \
         gen_ai.conversation.id",
        payload.harness, payload.event
    ))
}

/// Record the stem's own refusal of a tool call, naming the rule that refused it.
///
/// The profile derives `tool.denied` from "our own PreToolUse decision" as well as from
/// Claude's `PermissionDenied`, and only the dispatcher knows about the first: [`derive()`] sees
/// the payload alone, and a payload the stem is about to refuse looks exactly like one it is
/// about to allow. So the dispatcher tells the ledger, and the ledger writes one line.
///
/// This touches no session state. The same payload's before-tool records go through [`emit`],
/// which owns the state; a refusal adds a line, never a second reader and writer of the file.
///
/// # Errors
///
/// [`Error::Io`] when the journal cannot be written, [`Error::Json`] when a record cannot be
/// serialized, and [`Error::Harness`] when the clock's own timestamp names no month.
pub fn emit_denied(root: &Path, payload: &Payload, rule: &str, now: &dyn Now) -> Result<usize> {
    let time = now.rfc3339_utc();
    let month = month_of(&time)?;
    let records = derive_denied(&Checkout::of(root, payload), payload, rule);
    append(root, &records, &time, &month)?;
    Ok(records.len())
}

/// Append these records to the month's journal, stamped with the time they were derived at.
///
/// The one writer of the journal: [`emit`] and [`emit_denied`] both come through here, so the
/// file is created in one place and a line's shape cannot drift between the two.
fn append(root: &Path, records: &[Record], time: &str, month: &str) -> Result<()> {
    if records.is_empty() {
        return Ok(());
    }
    let journal = layout::friction_journal(root, month);

    let mut lines = String::new();
    for record in records.iter().map(|record| record.clone().stamped(time)) {
        let line = serde_json::to_string(&record).map_err(|source| Error::Json {
            path: Some(journal.clone()),
            source,
        })?;
        lines.push_str(&line);
        lines.push('\n');
    }

    files::make_dir(&layout::friction_dir(root))?;
    let mut file = fs::OpenOptions::new()
        .create(true)
        .append(true)
        .open(&journal)
        .map_err(Error::io(&journal))?;
    file.write_all(lines.as_bytes())
        .map_err(Error::io(&journal))
}

/// `plotplot friction emit --harness <h>`: the face, from arguments and stdin to an exit code.
///
/// It writes nothing on stdout. The face is registered as a hook entry in every bundle, and a
/// vendor reads a hook's stdout as an answer, so the only thing this face says is its code.
pub fn run(
    root: &Path,
    args: &FrictionArgs,
    stdin: &str,
    _stdout: &mut dyn Write,
    stderr: &mut dyn Write,
) -> i32 {
    let FrictionFace::Emit(arg) = &args.face;
    let written =
        parse_payload(arg.harness, stdin).and_then(|payload| emit(root, &payload, &SystemClock));
    match written {
        Ok(_) => 0,
        Err(error) => {
            // The failure leaves on the code whether or not the sentence does: a caller that
            // has already closed this stream cannot be told anything, and nothing else here
            // can act on a stream that is gone.
            let _ = writeln!(stderr, "{error}");
            1
        }
    }
}

/// The session's state as it stands, or a fresh one when the session is new.
pub fn read_state(path: &Path) -> Result<SessionState> {
    let Some(text) = files::read_if_present(path)? else {
        return Ok(SessionState::new());
    };
    serde_json::from_str(&text).map_err(|source| Error::Json {
        path: Some(path.to_path_buf()),
        source,
    })
}

fn write_state(path: &Path, state: &SessionState) -> Result<()> {
    let Some(directory) = path.parent() else {
        return Err(Error::Io {
            path: path.to_path_buf(),
            source: std::io::Error::other("the state path has no directory"),
        });
    };
    files::make_dir(directory)?;
    let text = serde_json::to_string(state).map_err(|source| Error::Json {
        path: Some(path.to_path_buf()),
        source,
    })?;
    fs::write(path, text).map_err(Error::io(path))
}

#[cfg(test)]
mod tests;
