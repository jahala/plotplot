//! What one hook payload says about friction: pure over the payload, the checkout and what the
//! session has done so far.

use std::collections::BTreeMap;

use serde::{Deserialize, Serialize};
use serde_json::Value;

use crate::checkout::{Checkout, RepoPath};
use crate::files;
use crate::friction::record::{EVENT_NAME, Kind, PathKind, Record, path_kind};
use crate::harness::{Payload, harness_label, harness_version, usage_tokens};
use crate::shell::{Script, unquote};
use crate::tool::{bare_tool_name, input_paths, shell_command};

/// How far back a repeated tool input still counts as a retry, in before-tool payloads.
pub const RETRY_WINDOW: usize = 5;

/// What one session has to remember for the kinds that count repetition.
///
/// Keys are repo-relative paths; a path outside the repository is keyed by the sha256 of its
/// text, so a re-read outside still counts without the state file holding a home path.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct SessionState {
    /// How often each path was read.
    pub reads: BTreeMap<String, u64>,
    /// How often each path was edited.
    pub edits: BTreeMap<String, u64>,
    /// How often each test runner was run.
    pub tests: BTreeMap<String, u64>,
    /// How often each tool was called, for the receipt draft.
    pub tool_calls: BTreeMap<String, u64>,
    /// The last [`RETRY_WINDOW`] before-tool input hashes, oldest first.
    pub recent_inputs: Vec<String>,
    /// Whether this session has edited anything yet; searches before that are fanout.
    pub edited: bool,
}

impl SessionState {
    /// A session that has done nothing yet.
    pub fn new() -> SessionState {
        SessionState::default()
    }
}

/// What one tool call did, as far as the ledger cares.
enum Action {
    Read(Vec<String>),
    Search,
    Edit(Vec<String>),
    Test(String),
    Nothing,
}

/// Everything every record on this payload shares.
struct Envelope<'a> {
    payload: &'a Payload,
    checkout: &'a Checkout,
    conversation: String,
}

impl Envelope<'_> {
    fn record(&self, kind: Kind) -> Record {
        Record {
            time: String::new(),
            event_name: EVENT_NAME.to_owned(),
            kind,
            harness: harness_label(self.payload.harness).to_owned(),
            harness_version: harness_version(self.payload),
            model: self.payload.model.clone(),
            conversation_id: self.conversation.clone(),
            operation_name: None,
            tool_name: None,
            tool_call_id: None,
            compacted: None,
            input_tokens: None,
            output_tokens: None,
            path: None,
            path_kind: None,
            rule: None,
            error_type: None,
            count: 1,
            agent_id: self.payload.agent_id.clone(),
        }
    }

    /// The record with the path attributes the profile allows for it.
    fn with_path(&self, mut record: Record, path: &RepoPath) -> Record {
        match path {
            RepoPath::Inside(relative) => {
                record.path_kind = Some(path_kind(relative));
                record.path = Some(relative.clone());
            }
            RepoPath::Outside => record.path_kind = Some(PathKind::Outside),
        }
        record
    }

    fn tool(&self) -> Option<String> {
        self.payload.tool_name.clone()
    }
}

/// The records one payload earns, given what the session has done so far.
///
/// Pure over its arguments: it reads the payload and the state, updates the state, and
/// returns records whose `time` [`crate::friction::emit`] fills in. `checkout` is where the session stands, which
/// every path is made relative to.
pub fn derive(checkout: &Checkout, payload: &Payload, state: &mut SessionState) -> Vec<Record> {
    let Some(conversation) = payload.session_id.clone() else {
        return Vec::new();
    };
    let envelope = Envelope {
        payload,
        checkout,
        conversation,
    };
    let harness = payload.harness;
    let event = payload.event.as_str();

    if event == harness.before_tool_event() {
        return before_tool(&envelope, state);
    }
    if event == harness.session_end_event() {
        return vec![session_ended(&envelope)];
    }
    match event {
        "PostToolUse" | "PostToolUseFailure" | "AfterTool" => post_tool(&envelope, state),
        "PermissionDenied" => tool_denied(&envelope),
        "PreCompact" | "PreCompress" => vec![context_compacted(&envelope)],
        _ => Vec::new(),
    }
}

fn before_tool(envelope: &Envelope, state: &mut SessionState) -> Vec<Record> {
    let Some(tool) = envelope.tool() else {
        return Vec::new();
    };
    // A payload carrying no input hashes as the empty string, which no JSON value's own
    // rendering can produce, so "this call named no input" stays a value of its own and is
    // never confused with some input that happened to be short.
    let input = match envelope.payload.tool_input.as_ref() {
        Some(input) => input.to_string(),
        None => String::new(),
    };
    let hash = files::sha256(format!("{tool}\u{0}{input}").as_bytes());

    let repeated = state.recent_inputs.iter().any(|seen| seen == &hash);
    state.recent_inputs.push(hash);
    let overflow = state.recent_inputs.len().saturating_sub(RETRY_WINDOW);
    state.recent_inputs.drain(..overflow);

    if !repeated {
        return Vec::new();
    }
    let mut record = envelope.record(Kind::ToolRetry);
    record.tool_name = Some(tool);
    record.tool_call_id = Some(envelope.payload.tool_call_id.clone());
    vec![record]
}

fn post_tool(envelope: &Envelope, state: &mut SessionState) -> Vec<Record> {
    let Some(tool) = envelope.tool() else {
        return Vec::new();
    };
    *state.tool_calls.entry(tool.clone()).or_insert(0) += 1;

    if let Some(error) = error_type(envelope.payload) {
        let mut record = envelope.record(Kind::ToolFailed);
        record.operation_name = Some("execute_tool".to_owned());
        record.tool_name = Some(tool);
        record.error_type = Some(error);
        return vec![first_path(envelope, record)];
    }

    match action(envelope.payload) {
        Action::Read(paths) => {
            repeated_paths(envelope, state, paths, Kind::FileReread, &tool, |s| {
                &mut s.reads
            })
        }
        Action::Edit(paths) => {
            state.edited = true;
            repeated_paths(envelope, state, paths, Kind::EditChurn, &tool, |s| {
                &mut s.edits
            })
        }
        Action::Search => {
            if state.edited {
                return Vec::new();
            }
            let mut record = envelope.record(Kind::SearchFanout);
            record.tool_name = Some(tool);
            vec![record]
        }
        Action::Test(runner) => {
            let seen = state.tests.entry(runner).or_insert(0);
            *seen += 1;
            if *seen < 2 {
                return Vec::new();
            }
            let mut record = envelope.record(Kind::TestLoop);
            record.tool_name = Some(tool);
            vec![record]
        }
        Action::Nothing => Vec::new(),
    }
}

/// One record per path this session has already touched under `counter`.
fn repeated_paths(
    envelope: &Envelope,
    state: &mut SessionState,
    paths: Vec<String>,
    kind: Kind,
    tool: &str,
    counter: fn(&mut SessionState) -> &mut BTreeMap<String, u64>,
) -> Vec<Record> {
    let mut records = Vec::new();
    for raw in paths {
        let path = envelope.checkout.place(&raw);
        let key = match &path {
            RepoPath::Inside(relative) => relative.clone(),
            RepoPath::Outside => files::sha256(raw.as_bytes()),
        };
        let seen = counter(state).entry(key).or_insert(0);
        *seen += 1;
        if *seen < 2 {
            continue;
        }
        let mut record = envelope.record(kind);
        record.tool_name = Some(tool.to_owned());
        records.push(envelope.with_path(record, &path));
    }
    records
}

fn tool_denied(envelope: &Envelope) -> Vec<Record> {
    let Some(tool) = envelope.tool() else {
        return Vec::new();
    };
    let mut record = envelope.record(Kind::ToolDenied);
    record.operation_name = Some("execute_tool".to_owned());
    record.tool_name = Some(tool);
    vec![first_path(envelope, record)]
}

fn context_compacted(envelope: &Envelope) -> Record {
    let mut record = envelope.record(Kind::ContextCompacted);
    record.compacted = Some(true);
    record
}

fn session_ended(envelope: &Envelope) -> Record {
    let (input, output) = usage_tokens(envelope.payload);
    let mut record = envelope.record(Kind::SessionEnded);
    record.input_tokens = Some(input);
    record.output_tokens = Some(output);
    record
}

/// The record with the first path its tool names, when the tool names one.
fn first_path(envelope: &Envelope, record: Record) -> Record {
    match tool_paths(envelope.payload).first() {
        Some(raw) => envelope.with_path(record, &envelope.checkout.place(raw)),
        None => record,
    }
}

/// Every path this payload's tool names, whether through its input or its command.
fn tool_paths(payload: &Payload) -> Vec<String> {
    if let Some(command) = shell_command(payload) {
        let script = Script::read(&command);
        let written = script.written();
        return if written.is_empty() {
            read_targets(&script)
        } else {
            written
        };
    }
    input_paths_of(payload)
}

/// The paths this payload's tool input names, and none when it carries no input.
///
/// Nothing is dropped here: a payload with no `tool_input` names no path, and no path is a
/// value the ledger has a meaning for, not a reading that failed. Where the difference
/// matters — a write whose target the boundary has to see — the caller reads `tool_input`
/// itself rather than this, which is what [`crate::deny`] does.
fn input_paths_of(payload: &Payload) -> Vec<String> {
    match payload.tool_input.as_ref() {
        Some(input) => input_paths(input),
        None => Vec::new(),
    }
}

/// The `error.type` for a failed tool call, or `None` when the call succeeded.
///
/// A vendor's error message is tool output, which the profile forbids, so the type is
/// structural: the exit code when there is one, and `tool_error` when there is not.
pub(super) fn error_type(payload: &Payload) -> Option<String> {
    let code = payload
        .tool_response
        .as_ref()
        .and_then(|response| response.get("exit_code"))
        .and_then(Value::as_i64);
    let response_error = payload
        .tool_response
        .as_ref()
        .and_then(|response| response.get("error"))
        .is_some_and(|error| !error.is_null());

    let failed = payload.event == "PostToolUseFailure"
        || payload.tool_error.is_some()
        || response_error
        || matches!(code, Some(code) if code != 0);
    if !failed {
        return None;
    }
    match code {
        Some(code) if code != 0 => Some(format!("exit_code:{code}")),
        _ => Some("tool_error".to_owned()),
    }
}

const TEST_RUNNERS: [&[&str]; 9] = [
    &["cargo", "test"],
    &["npm", "test"],
    &["pnpm", "test"],
    &["bun", "test"],
    &["go", "test"],
    &["node", "--test"],
    &["pytest"],
    &["vitest"],
    &["jest"],
];

const READ_TOOLS: [&str; 3] = ["Read", "tilth_read", "read_file"];
const SEARCH_TOOLS: [&str; 5] = ["Grep", "Glob", "tilth_search", "grep_search", "glob"];
const EDIT_TOOLS: [&str; 7] = [
    "Edit",
    "Write",
    "MultiEdit",
    "tilth_write",
    "write_file",
    "replace",
    "apply_patch",
];

/// What a successful tool call did.
fn action(payload: &Payload) -> Action {
    let Some(tool) = payload.tool_name.as_deref() else {
        return Action::Nothing;
    };
    if let Some(command) = shell_command(payload) {
        return command_action(&command);
    }
    let bare = bare_tool_name(tool);
    if READ_TOOLS.contains(&bare) {
        return Action::Read(input_paths_of(payload));
    }
    if EDIT_TOOLS.contains(&bare) {
        return Action::Edit(input_paths_of(payload));
    }
    if SEARCH_TOOLS.contains(&bare) {
        return Action::Search;
    }
    Action::Nothing
}

/// What a shell command did: run tests, search, or read files.
fn command_action(command: &str) -> Action {
    let script = Script::read(command);
    let commands = script.commands();

    if let Some(runner) = commands.iter().find_map(|words| test_runner(words)) {
        return Action::Test(runner);
    }
    if commands.iter().any(|words| words.first() == Some(&"rg")) {
        return Action::Search;
    }
    // A command that writes is not a read, whatever it reads from: `cat > file` is a write.
    if !script.written().is_empty() {
        return Action::Nothing;
    }
    let paths = read_targets(&script);
    if paths.is_empty() {
        Action::Nothing
    } else {
        Action::Read(paths)
    }
}

/// The test runner a command starts with, as the key the session counts it by.
fn test_runner(words: &[&str]) -> Option<String> {
    TEST_RUNNERS
        .iter()
        .find(|runner| words.starts_with(runner))
        .map(|runner| runner.join(" "))
}

/// The files a command reads with `cat` or `sed -n`.
fn read_targets(script: &Script) -> Vec<String> {
    let mut paths = Vec::new();
    for words in script.commands() {
        let Some((command, arguments)) = words.split_first() else {
            continue;
        };
        match *command {
            "cat" => paths.extend(
                arguments
                    .iter()
                    .filter(|argument| !argument.starts_with('-'))
                    .map(|argument| unquote(argument).to_owned()),
            ),
            "sed" if arguments.contains(&"-n") => {
                if let Some(path) = arguments.last() {
                    if !path.starts_with('-') {
                        paths.push(unquote(path).to_owned());
                    }
                }
            }
            _ => {}
        }
    }
    paths
}

/// The one `tool.denied` record a refusal by the stem's own deny list earns.
///
/// Pure over its arguments, like [`derive()`], and empty for the same two reasons: a payload
/// with no session id has no `gen_ai.conversation.id`, and a payload naming no tool has none
/// of the per-kind attributes the profile requires for this kind.
pub fn derive_denied(checkout: &Checkout, payload: &Payload, rule: &str) -> Vec<Record> {
    let Some(conversation) = payload.session_id.clone() else {
        return Vec::new();
    };
    let envelope = Envelope {
        payload,
        checkout,
        conversation,
    };
    let mut records = tool_denied(&envelope);
    for record in &mut records {
        record.rule = Some(rule.to_owned());
    }
    records
}
