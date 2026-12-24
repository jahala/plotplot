//! One friction record, in the shape `contracts/friction-profile.md` pins.

use serde::{Deserialize, Serialize};

/// `event.name` on every record this emitter writes.
pub const EVENT_NAME: &str = "plotplot.friction";

/// The pinned kinds of `contracts/friction-profile.md`.
///
/// All thirteen are here because the vocabulary is the contract's, not the stem's; the
/// harness-session emitter below produces nine of them, and `gate.retry`, `worker.wedged`
/// and `model.call` come from pleach, umbel and mull writing into the same journal.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
pub enum Kind {
    #[serde(rename = "tool.denied")]
    ToolDenied,
    #[serde(rename = "tool.failed")]
    ToolFailed,
    #[serde(rename = "tool.retry")]
    ToolRetry,
    #[serde(rename = "file.reread")]
    FileReread,
    #[serde(rename = "search.fanout")]
    SearchFanout,
    #[serde(rename = "edit.churn")]
    EditChurn,
    #[serde(rename = "test.loop")]
    TestLoop,
    #[serde(rename = "stop.refused")]
    StopRefused,
    #[serde(rename = "context.compacted")]
    ContextCompacted,
    #[serde(rename = "session.ended")]
    SessionEnded,
    #[serde(rename = "gate.retry")]
    GateRetry,
    #[serde(rename = "worker.wedged")]
    WorkerWedged,
    #[serde(rename = "model.call")]
    ModelCall,
}

impl Kind {
    /// The dotted name the profile spells.
    pub fn as_str(self) -> &'static str {
        match self {
            Kind::ToolDenied => "tool.denied",
            Kind::ToolFailed => "tool.failed",
            Kind::ToolRetry => "tool.retry",
            Kind::FileReread => "file.reread",
            Kind::SearchFanout => "search.fanout",
            Kind::EditChurn => "edit.churn",
            Kind::TestLoop => "test.loop",
            Kind::StopRefused => "stop.refused",
            Kind::ContextCompacted => "context.compacted",
            Kind::SessionEnded => "session.ended",
            Kind::GateRetry => "gate.retry",
            Kind::WorkerWedged => "worker.wedged",
            Kind::ModelCall => "model.call",
        }
    }
}

impl std::fmt::Display for Kind {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(self.as_str())
    }
}

/// What a path is, for the reducer that groups by it.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum PathKind {
    Prod,
    Test,
    Doc,
    Config,
    /// Outside the repository. The path itself is never recorded, only this.
    Outside,
}

impl PathKind {
    /// The lowercase name the profile spells.
    pub fn as_str(self) -> &'static str {
        match self {
            PathKind::Prod => "prod",
            PathKind::Test => "test",
            PathKind::Doc => "doc",
            PathKind::Config => "config",
            PathKind::Outside => "outside",
        }
    }
}

impl std::fmt::Display for PathKind {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(self.as_str())
    }
}

/// One line of `.plotplot/friction/<yyyy-mm>.jsonl`.
///
/// Field names are the profile's, in the profile's order. An `Option<Option<T>>` is the
/// difference between "the profile does not ask for this key on this kind" (absent) and
/// "the key is required and the harness never told us" (present, `null`); the profile makes
/// that distinction explicitly for `gen_ai.request.model`, and the per-kind table repeats it
/// for the session-end token counts.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Record {
    /// UTC, RFC 3339, ending in `Z`. Empty until [`crate::friction::emit`] stamps it.
    pub time: String,
    #[serde(rename = "event.name")]
    pub event_name: String,
    #[serde(rename = "plotplot.kind")]
    pub kind: Kind,
    #[serde(rename = "plotplot.harness")]
    pub harness: String,
    #[serde(
        rename = "plotplot.harness.version",
        default,
        skip_serializing_if = "Option::is_none"
    )]
    pub harness_version: Option<String>,
    #[serde(
        rename = "gen_ai.request.model",
        default,
        skip_serializing_if = "Option::is_none"
    )]
    pub model: Option<String>,
    #[serde(rename = "gen_ai.conversation.id")]
    pub conversation_id: String,
    #[serde(
        rename = "gen_ai.operation.name",
        default,
        skip_serializing_if = "Option::is_none"
    )]
    pub operation_name: Option<String>,
    #[serde(
        rename = "gen_ai.tool.name",
        default,
        skip_serializing_if = "Option::is_none"
    )]
    pub tool_name: Option<String>,
    #[serde(
        rename = "gen_ai.tool.call.id",
        default,
        skip_serializing_if = "Option::is_none"
    )]
    pub tool_call_id: Option<Option<String>>,
    #[serde(
        rename = "gen_ai.conversation.compacted",
        default,
        skip_serializing_if = "Option::is_none"
    )]
    pub compacted: Option<bool>,
    #[serde(
        rename = "gen_ai.usage.input_tokens",
        default,
        skip_serializing_if = "Option::is_none"
    )]
    pub input_tokens: Option<Option<u64>>,
    #[serde(
        rename = "gen_ai.usage.output_tokens",
        default,
        skip_serializing_if = "Option::is_none"
    )]
    pub output_tokens: Option<Option<u64>>,
    #[serde(
        rename = "plotplot.path",
        default,
        skip_serializing_if = "Option::is_none"
    )]
    pub path: Option<String>,
    #[serde(
        rename = "plotplot.path.kind",
        default,
        skip_serializing_if = "Option::is_none"
    )]
    pub path_kind: Option<PathKind>,
    #[serde(rename = "plotplot.rule", default)]
    pub rule: Option<String>,
    #[serde(
        rename = "error.type",
        default,
        skip_serializing_if = "Option::is_none"
    )]
    pub error_type: Option<String>,
    #[serde(rename = "plotplot.count")]
    pub count: u64,
    #[serde(rename = "plotplot.agent.id", default)]
    pub agent_id: Option<String>,
}

impl Record {
    /// The same record with the envelope's `time` filled in.
    pub fn stamped(mut self, time: &str) -> Record {
        self.time = time.to_owned();
        self
    }
}

/// What a repo-relative path is, per the profile's five kinds.
pub fn path_kind(relative: &str) -> PathKind {
    let segments: Vec<&str> = relative.split('/').collect();
    let name = segments.last().copied().unwrap_or(relative);
    let directories = &segments[..segments.len().saturating_sub(1)];

    if directories
        .iter()
        .any(|segment| matches!(*segment, "test" | "tests" | "spec" | "__tests__"))
        || name.contains(".test.")
        || name.contains(".spec.")
    {
        return PathKind::Test;
    }
    let extension = match name.rsplit_once('.') {
        Some((_, extension)) => extension,
        // A name with no dot has no extension. That is what the file is called, not a
        // reading that failed, so it falls through to the kinds that do not need one.
        None => "",
    };
    let at_root = directories.is_empty();
    if matches!(extension, "md" | "txt" | "html")
        && (at_root || directories.first() == Some(&"docs"))
    {
        return PathKind::Doc;
    }
    if name.starts_with('.') || (at_root && matches!(extension, "toml" | "json" | "yaml" | "yml")) {
        return PathKind::Config;
    }
    PathKind::Prod
}
