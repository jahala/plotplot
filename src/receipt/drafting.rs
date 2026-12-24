//! What one session leaves for a receipt to stand on: a draft, written when it ends.

use std::collections::BTreeMap;
use std::fs;
use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};

use crate::error::{Error, Result};
use crate::friction::derivation::SessionState;
use crate::harness::{Payload, harness_label, harness_version, usage_tokens};
use crate::layout::session_file_name;
use crate::{files, layout};

/// The principal a session driven from a terminal has, in tend's vocabulary.
pub const PRINCIPAL_CLI: &str = "cli";

/// `.plotplot/receipts/drafts/<session_id>.json`, the unsigned v0 draft.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Draft {
    pub harness: DraftHarness,
    /// The models the payload named; empty when it named none.
    pub models: Vec<String>,
    pub principal: String,
    pub sessions: Vec<String>,
    pub cost: Cost,
    pub friction: Friction,
}

/// Which harness produced the session, and at which version when it says.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct DraftHarness {
    pub name: String,
    pub version: Option<String>,
}

/// What the session cost, in the units a hook can know. Never estimated.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Cost {
    pub input_tokens: Option<u64>,
    pub output_tokens: Option<u64>,
    /// Wall time is not derivable from a session-end payload alone, so it is always null here.
    pub wall_seconds: Option<u64>,
    pub tool_calls: BTreeMap<String, u64>,
}

/// The digest of the session's friction state, when the ledger kept one.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Friction {
    pub summary: Option<Sha256Digest>,
}

/// A sha256, hex encoded, in the `{"sha256": …}` shape the predicate uses throughout.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Sha256Digest {
    pub sha256: String,
}

/// The draft a payload and a session's friction state make, as a value.
///
/// Pure: the caller supplies the state and the digest of the bytes it was read from, and
/// nothing here touches the disk.
pub fn build(
    payload: &Payload,
    state: Option<&SessionState>,
    summary: Option<String>,
) -> Result<Draft> {
    let session = payload.session_id.clone().ok_or_else(|| Error::Harness {
        problem: format!(
            "the {} {} payload has no session_id, and a receipt draft is named by its session",
            payload.harness, payload.event
        ),
    })?;
    let (input_tokens, output_tokens) = usage_tokens(payload);

    Ok(Draft {
        harness: DraftHarness {
            name: harness_label(payload.harness).to_owned(),
            version: harness_version(payload),
        },
        models: payload.model.clone().into_iter().collect(),
        principal: PRINCIPAL_CLI.to_owned(),
        sessions: vec![session],
        cost: Cost {
            input_tokens,
            output_tokens,
            wall_seconds: None,
            tool_calls: state
                .map(|state| state.tool_calls.clone())
                .unwrap_or_default(),
        },
        friction: Friction {
            summary: summary.map(|sha256| Sha256Digest { sha256 }),
        },
    })
}

/// Write this session's draft, replacing any draft the session already has.
///
/// Returns the path written.
pub fn draft(root: &Path, payload: &Payload) -> Result<PathBuf> {
    let session = payload
        .session_id
        .as_deref()
        .ok_or_else(|| Error::Harness {
            problem: format!(
                "the {} {} payload has no session_id, and a receipt draft is named by its session",
                payload.harness, payload.event
            ),
        })?;
    let session = session_file_name(session)?;

    let state_path = layout::friction_state(root, session);
    let (state, summary) = match files::bytes_if_present(&state_path)? {
        Some(bytes) => {
            let state: SessionState =
                serde_json::from_slice(&bytes).map_err(|source| Error::Json {
                    path: Some(state_path.clone()),
                    source,
                })?;
            (Some(state), Some(files::sha256(&bytes)))
        }
        None => (None, None),
    };

    let draft = build(payload, state.as_ref(), summary)?;
    let text = serde_json::to_string_pretty(&draft)
        .map_err(|source| Error::Json { path: None, source })?;

    let directory = layout::receipt_drafts_dir(root);
    fs::create_dir_all(&directory).map_err(Error::io(&directory))?;
    let path = layout::receipt_draft(root, session);
    fs::write(&path, format!("{text}\n")).map_err(Error::io(&path))?;
    Ok(path)
}
