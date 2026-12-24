//! The tests of `friction` and its modules.

use super::derivation::*;
use super::record::*;
use super::*;
use crate::clock::*;
use std::fs;
use std::path::Path;

use serde_json::Value;

use crate::checkout::Checkout;
use crate::error::Error;
use crate::harness::parse_payload;
use crate::harness::{Harness, Payload};
use crate::layout;
use serde_json::json;
use std::path::PathBuf;

fn payloads() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/payloads")
}

fn fixture(harness: Harness, name: &str) -> Payload {
    let path = payloads().join(harness.name()).join(format!("{name}.json"));
    let json = fs::read_to_string(&path).unwrap_or_else(|e| panic!("{}: {e}", path.display()));
    parse_payload(harness, &json).unwrap_or_else(|e| panic!("{}: {e}", path.display()))
}

fn root() -> &'static Checkout {
    static ROOT: std::sync::OnceLock<Checkout> = std::sync::OnceLock::new();
    ROOT.get_or_init(|| Checkout::at(Path::new("/work/repo")))
}

/// The records of a payload whose session stands at the top of the checkout it names.
fn derive(planted: &Checkout, payload: &Payload, state: &mut SessionState) -> Vec<Record> {
    let own = payload.cwd.as_deref().map(Checkout::at);
    super::derive(own.as_ref().unwrap_or(planted), payload, state)
}

fn kinds(records: &[Record]) -> Vec<&'static str> {
    records.iter().map(|record| record.kind.as_str()).collect()
}

/// A payload of any tool, as the vendor would shape it.
fn tool_payload(harness: Harness, event: &str, tool: &str, input: Value) -> Payload {
    let json = json!({
        "hook_event_name": event,
        "session_id": "6f3c1b2a",
        "cwd": "/work/repo",
        "model": "claude-opus-5",
        "tool_name": tool,
        "tool_input": input,
        "tool_use_id": "toolu_01",
    })
    .to_string();
    parse_payload(harness, &json).expect("a parsed payload")
}

fn claude_post(tool: &str, input: Value) -> Payload {
    tool_payload(Harness::Claude, "PostToolUse", tool, input)
}

fn claude_bash(event: &str, command: &str) -> Payload {
    tool_payload(
        Harness::Claude,
        event,
        "Bash",
        json!({ "command": command }),
    )
}

// -----------------------------------------------------------------------------------
// the profile's tables, written here as data
// -----------------------------------------------------------------------------------

/// `contracts/friction-profile.md`, "the envelope (issue 35)".
const ENVELOPE: [&str; 6] = [
    "time",
    "event.name",
    "plotplot.kind",
    "plotplot.count",
    "plotplot.harness",
    "gen_ai.conversation.id",
];

/// `contracts/friction-profile.md`, "the pinned kinds", column one.
const PINNED_KINDS: [&str; 13] = [
    "tool.denied",
    "tool.failed",
    "tool.retry",
    "file.reread",
    "search.fanout",
    "edit.churn",
    "test.loop",
    "stop.refused",
    "context.compacted",
    "session.ended",
    "gate.retry",
    "worker.wedged",
    "model.call",
];

/// `contracts/friction-profile.md`, "per-kind attributes beyond the envelope".
const PER_KIND: [(&str, &[&str]); 13] = [
    (
        "tool.denied",
        &["gen_ai.operation.name", "gen_ai.tool.name"],
    ),
    (
        "tool.failed",
        &["gen_ai.operation.name", "gen_ai.tool.name", "error.type"],
    ),
    ("tool.retry", &["gen_ai.tool.name", "gen_ai.tool.call.id"]),
    ("file.reread", &["gen_ai.tool.name"]),
    ("search.fanout", &["gen_ai.tool.name"]),
    ("edit.churn", &["gen_ai.tool.name"]),
    ("test.loop", &["gen_ai.tool.name"]),
    ("stop.refused", &["plotplot.rule"]),
    ("context.compacted", &["gen_ai.conversation.compacted"]),
    (
        "session.ended",
        &["gen_ai.usage.input_tokens", "gen_ai.usage.output_tokens"],
    ),
    ("gate.retry", &["plotplot.node", "plotplot.gate"]),
    ("worker.wedged", &["plotplot.worker"]),
    (
        "model.call",
        &[
            "gen_ai.provider.name",
            "gen_ai.request.model",
            "gen_ai.usage.input_tokens",
            "gen_ai.usage.output_tokens",
        ],
    ),
];

/// `contracts/friction-profile.md`, "the pinned kinds", the path column.
const PATH_REQUIRED: [(&str, bool); 13] = [
    ("tool.denied", true),
    ("tool.failed", true),
    ("tool.retry", false),
    ("file.reread", true),
    ("search.fanout", false),
    ("edit.churn", true),
    ("test.loop", true),
    ("stop.refused", false),
    ("context.compacted", false),
    ("session.ended", false),
    ("gate.retry", false),
    ("worker.wedged", false),
    ("model.call", false),
];

/// Where the profile's path column cannot be met by this emitter, and why.
///
/// `test.loop` is a command, not a file, so no payload it derives from names a path;
/// `tool.denied` and `tool.failed` name one only when the tool that was denied or failed
/// named one. Reported to the umbrella agent rather than papered over: the record is
/// still written, with the two path keys absent rather than invented.
const PATH_GAPS: [&str; 3] = ["test.loop", "tool.denied", "tool.failed"];

// -----------------------------------------------------------------------------------
// what each fixture earns
// -----------------------------------------------------------------------------------

#[test]
fn every_fixture_payload_earns_exactly_the_kinds_the_profile_names() {
    let table: [(Harness, &str, &[&str]); 26] = [
        (Harness::Claude, "PermissionDenied", &["tool.denied"]),
        (Harness::Claude, "PostToolUse", &[]),
        (Harness::Claude, "PostToolUseFailure", &["tool.failed"]),
        (Harness::Claude, "PreCompact", &["context.compacted"]),
        (Harness::Claude, "PreToolUse", &[]),
        (Harness::Claude, "SessionEnd", &["session.ended"]),
        (Harness::Claude, "SessionStart", &[]),
        (Harness::Claude, "Stop", &[]),
        (Harness::Claude, "UserPromptSubmit", &[]),
        (Harness::Claude, "leaky-PostToolUse", &[]),
        (Harness::Claude, "no-cwd-PreToolUse", &[]),
        (Harness::Claude, "no-input-PreToolUse", &[]),
        (Harness::Gemini, "AfterAgent", &[]),
        (Harness::Gemini, "AfterTool", &[]),
        (Harness::Gemini, "BeforeTool", &[]),
        (Harness::Gemini, "PreCompress", &["context.compacted"]),
        (Harness::Gemini, "SessionEnd", &["session.ended"]),
        (Harness::Gemini, "SessionStart", &[]),
        (Harness::Gemini, "leaky-AfterTool", &[]),
        (Harness::Codex, "PostToolUse", &[]),
        (Harness::Codex, "PreCompact", &["context.compacted"]),
        (Harness::Codex, "PreToolUse", &[]),
        (Harness::Codex, "SessionStart", &[]),
        (Harness::Codex, "Stop", &["session.ended"]),
        (Harness::Codex, "UserPromptSubmit", &[]),
        (Harness::Codex, "leaky-PostToolUse", &["tool.failed"]),
    ];
    for (harness, name, expected) in table {
        let mut state = SessionState::new();
        let records = derive(root(), &fixture(harness, name), &mut state);
        assert_eq!(kinds(&records), expected.to_vec(), "{harness}/{name}");
    }
}

#[test]
fn a_failure_names_the_kind_of_error_and_never_the_message() {
    let mut state = SessionState::new();
    let records = derive(
        root(),
        &fixture(Harness::Claude, "PostToolUseFailure"),
        &mut state,
    );
    assert_eq!(records[0].error_type.as_deref(), Some("tool_error"));
    assert_eq!(records[0].path.as_deref(), Some("src/lock.rs"));
    assert_eq!(records[0].path_kind, Some(PathKind::Prod));

    let mut state = SessionState::new();
    let records = derive(
        root(),
        &fixture(Harness::Codex, "leaky-PostToolUse"),
        &mut state,
    );
    assert_eq!(records[0].error_type.as_deref(), Some("exit_code:1"));
    assert_eq!(records[0].path.as_deref(), Some("notes/onboarding.md"));
}

#[test]
fn a_denial_names_the_tool_and_the_path_the_tool_aimed_at() {
    let mut state = SessionState::new();
    let records = derive(
        root(),
        &fixture(Harness::Claude, "PermissionDenied"),
        &mut state,
    );
    assert_eq!(records[0].tool_name.as_deref(), Some("Write"));
    assert_eq!(records[0].operation_name.as_deref(), Some("execute_tool"));
    assert_eq!(records[0].path.as_deref(), Some("garden.lock"));
    assert_eq!(records[0].path_kind, Some(PathKind::Prod));
    assert_eq!(records[0].rule, None, "the vendor's reason is not our rule");
}

#[test]
fn a_compaction_says_so_in_the_conventions_own_attribute() {
    for (harness, name) in [
        (Harness::Claude, "PreCompact"),
        (Harness::Gemini, "PreCompress"),
        (Harness::Codex, "PreCompact"),
    ] {
        let mut state = SessionState::new();
        let records = derive(root(), &fixture(harness, name), &mut state);
        assert_eq!(records[0].compacted, Some(true), "{harness}/{name}");
    }
}

#[test]
fn a_session_end_carries_token_counts_only_when_the_payload_does() {
    let mut state = SessionState::new();
    let records = derive(root(), &fixture(Harness::Claude, "SessionEnd"), &mut state);
    assert_eq!(records[0].input_tokens, Some(None));
    assert_eq!(records[0].output_tokens, Some(None));

    let json = json!({
        "hook_event_name": "SessionEnd",
        "session_id": "s",
        "cwd": "/work/repo",
        "usage": {"input_tokens": 12_000, "output_tokens": 900},
    })
    .to_string();
    let payload = parse_payload(Harness::Claude, &json).expect("a parsed payload");
    let records = derive(root(), &payload, &mut SessionState::new());
    assert_eq!(records[0].input_tokens, Some(Some(12_000)));
    assert_eq!(records[0].output_tokens, Some(Some(900)));
}

// -----------------------------------------------------------------------------------
// what a session remembers
// -----------------------------------------------------------------------------------

#[test]
fn the_second_read_of_one_path_is_a_reread_and_the_first_is_not() {
    let mut state = SessionState::new();
    let read = claude_post("Read", json!({"file_path": "/work/repo/src/lock.rs"}));
    assert!(derive(root(), &read, &mut state).is_empty());
    let records = derive(root(), &read, &mut state);
    assert_eq!(kinds(&records), ["file.reread"]);
    assert_eq!(records[0].path.as_deref(), Some("src/lock.rs"));
    assert_eq!(records[0].tool_name.as_deref(), Some("Read"));
    assert_eq!(kinds(&derive(root(), &read, &mut state)), ["file.reread"]);
}

#[test]
fn every_vendors_read_tool_counts_towards_the_same_path() {
    let mut state = SessionState::new();
    let claude = claude_post("Read", json!({"file_path": "/work/repo/src/lock.rs"}));
    let tilth = claude_post("mcp__tilth__tilth_read", json!({"path": "src/lock.rs"}));
    let gemini = tool_payload(
        Harness::Gemini,
        "AfterTool",
        "read_file",
        json!({"absolute_path": "/work/repo/src/lock.rs"}),
    );
    let shell = claude_bash("PostToolUse", "sed -n '1,40p' src/lock.rs");

    assert!(derive(root(), &claude, &mut state).is_empty());
    for repeat in [&tilth, &gemini, &shell] {
        assert_eq!(kinds(&derive(root(), repeat, &mut state)), ["file.reread"]);
    }
    assert_eq!(state.reads.get("src/lock.rs"), Some(&4));
}

#[test]
fn the_second_edit_of_one_path_is_churn() {
    let mut state = SessionState::new();
    let write = claude_post("Write", json!({"file_path": "src/lock.rs"}));
    let edit = claude_post("Edit", json!({"file_path": "/work/repo/src/lock.rs"}));
    assert!(derive(root(), &write, &mut state).is_empty());
    let records = derive(root(), &edit, &mut state);
    assert_eq!(kinds(&records), ["edit.churn"]);
    assert_eq!(records[0].path.as_deref(), Some("src/lock.rs"));
}

#[test]
fn a_codex_patch_counts_every_file_it_names() {
    let patch = "*** Begin Patch\n*** Update File: src/lock.rs\n*** Add File: tests/lock.rs\n*** End Patch\n";
    let apply = tool_payload(
        Harness::Codex,
        "PostToolUse",
        "apply_patch",
        json!({ "patch": patch }),
    );
    let mut state = SessionState::new();
    assert!(derive(root(), &apply, &mut state).is_empty());
    let records = derive(root(), &apply, &mut state);
    assert_eq!(kinds(&records), ["edit.churn", "edit.churn"]);
    assert_eq!(records[0].path.as_deref(), Some("src/lock.rs"));
    assert_eq!(records[1].path.as_deref(), Some("tests/lock.rs"));
    assert_eq!(records[1].path_kind, Some(PathKind::Test));
}

#[test]
fn a_second_run_of_one_test_runner_is_a_test_loop() {
    let mut state = SessionState::new();
    let first = claude_bash("PostToolUse", "cargo test --all-targets");
    let second = claude_bash("PostToolUse", "cargo test -- --nocapture");
    assert!(derive(root(), &first, &mut state).is_empty());
    let records = derive(root(), &second, &mut state);
    assert_eq!(kinds(&records), ["test.loop"]);
    assert_eq!(records[0].tool_name.as_deref(), Some("Bash"));
    assert_eq!(state.tests.get("cargo test"), Some(&2));
}

#[test]
fn every_runner_the_profile_names_is_counted_separately() {
    let mut state = SessionState::new();
    for command in [
        "cargo test",
        "npm test",
        "pnpm test",
        "bun test",
        "go test ./...",
        "node --test",
        "pytest -q",
        "vitest run",
        "jest --ci",
    ] {
        let payload = claude_bash("PostToolUse", command);
        assert!(
            derive(root(), &payload, &mut state).is_empty(),
            "{command} looped on its first run"
        );
    }
    assert_eq!(state.tests.len(), 9, "{:?}", state.tests);
    let payload = claude_bash("PostToolUse", "cargo test");
    assert_eq!(kinds(&derive(root(), &payload, &mut state)), ["test.loop"]);
}

#[test]
fn searches_before_the_first_edit_are_fanout_and_after_it_are_not() {
    let mut state = SessionState::new();
    let grep = claude_post("Grep", json!({"pattern": "derive"}));
    let rg = claude_bash("PostToolUse", "rg derive src");
    assert_eq!(kinds(&derive(root(), &grep, &mut state)), ["search.fanout"]);
    assert_eq!(kinds(&derive(root(), &rg, &mut state)), ["search.fanout"]);

    let edit = claude_post("Write", json!({"file_path": "src/lock.rs"}));
    assert!(derive(root(), &edit, &mut state).is_empty());
    assert!(derive(root(), &grep, &mut state).is_empty());
}

#[test]
fn the_same_input_within_the_window_is_a_retry_and_outside_it_is_not() {
    let mut state = SessionState::new();
    let bash = claude_bash("PreToolUse", "cargo test --all-targets");
    assert!(derive(root(), &bash, &mut state).is_empty());
    let records = derive(root(), &bash, &mut state);
    assert_eq!(kinds(&records), ["tool.retry"]);
    assert_eq!(records[0].tool_name.as_deref(), Some("Bash"));
    assert_eq!(records[0].tool_call_id, Some(Some("toolu_01".to_owned())));

    let mut state = SessionState::new();
    assert!(derive(root(), &bash, &mut state).is_empty());
    for index in 0..RETRY_WINDOW {
        let other = claude_bash("PreToolUse", &format!("echo {index}"));
        assert!(derive(root(), &other, &mut state).is_empty());
    }
    assert!(
        derive(root(), &bash, &mut state).is_empty(),
        "a repeat beyond the window is not a retry"
    );
}

#[test]
fn a_different_input_to_the_same_tool_is_not_a_retry() {
    let mut state = SessionState::new();
    assert!(derive(root(), &claude_bash("PreToolUse", "cargo test"), &mut state).is_empty());
    assert!(derive(root(), &claude_bash("PreToolUse", "cargo fmt"), &mut state).is_empty());
}

#[test]
fn a_payload_without_a_session_earns_nothing() {
    let json = r#"{"hook_event_name":"SessionEnd","cwd":"/work/repo"}"#;
    let payload = parse_payload(Harness::Claude, json).expect("a parsed payload");
    assert!(derive(root(), &payload, &mut SessionState::new()).is_empty());
}

#[test]
fn a_post_tool_event_counts_the_call_for_the_receipt() {
    let mut state = SessionState::new();
    derive(
        root(),
        &claude_post("Read", json!({"file_path": "src/lock.rs"})),
        &mut state,
    );
    derive(
        root(),
        &fixture(Harness::Claude, "PostToolUseFailure"),
        &mut state,
    );
    derive(root(), &claude_bash("PreToolUse", "cargo test"), &mut state);
    assert_eq!(state.tool_calls.get("Read"), Some(&1));
    assert_eq!(state.tool_calls.get("Edit"), Some(&1));
    assert_eq!(
        state.tool_calls.len(),
        2,
        "a before-tool event is not a call"
    );
}

// -----------------------------------------------------------------------------------
// what never reaches a record
// -----------------------------------------------------------------------------------

/// The strings the three leaky fixtures carry that no record may repeat.
const LEAKS: [&str; 5] = [
    "Rewrite the onboarding email",
    "onboarding-v2",
    "running 24 tests",
    "/Users/",
    "someone",
];

#[test]
fn the_leaky_fixtures_leak_nothing() {
    let leaky = [
        (Harness::Claude, "leaky-PostToolUse"),
        (Harness::Gemini, "leaky-AfterTool"),
        (Harness::Codex, "leaky-PostToolUse"),
    ];
    let mut seen = 0;
    for (harness, name) in leaky {
        let payload = fixture(harness, name);
        let mut state = SessionState::new();
        // Twice, so the write that is silent the first time earns its churn record and
        // there is something to search.
        let mut records = derive(root(), &payload, &mut state);
        records.extend(derive(root(), &payload, &mut state));
        assert!(!records.is_empty(), "{harness}/{name} produced no record");

        for record in &records {
            seen += 1;
            let line = serde_json::to_string(&record.clone().stamped("2026-09-09T00:00:00.000Z"))
                .expect("a serializable record");
            for leak in LEAKS {
                assert!(
                    !line.contains(leak),
                    "{harness}/{name} leaked {leak}: {line}"
                );
            }
            if let Some(path) = &record.path {
                assert!(!path.starts_with('/'), "{harness}/{name}: {path}");
            }
        }
    }
    assert_eq!(seen, 4, "one churn each and two failures from codex");
}

#[test]
fn a_path_outside_the_repository_is_a_kind_and_never_a_value() {
    let mut state = SessionState::new();
    let read = claude_post("Read", json!({"file_path": "/Users/someone/secrets.md"}));
    assert!(derive(root(), &read, &mut state).is_empty());
    let records = derive(root(), &read, &mut state);
    assert_eq!(kinds(&records), ["file.reread"]);
    assert_eq!(records[0].path, None);
    assert_eq!(records[0].path_kind, Some(PathKind::Outside));

    let line = serde_json::to_string(&records[0]).expect("a serializable record");
    assert!(!line.contains("/Users/"), "{line}");
    assert!(!line.contains("secrets"), "{line}");
}

#[test]
fn a_state_file_never_holds_a_path_from_outside_the_repository() {
    let mut state = SessionState::new();
    let read = claude_post("Read", json!({"file_path": "/Users/someone/secrets.md"}));
    derive(root(), &read, &mut state);
    let text = serde_json::to_string(&state).expect("a serializable state");
    assert!(!text.contains("secrets"), "{text}");
    assert!(!text.contains("/Users/"), "{text}");
}

// -----------------------------------------------------------------------------------
// every record against the profile's tables
// -----------------------------------------------------------------------------------

/// Every record this emitter can produce, from the fixtures and from the sessions that
/// need a second event to say anything.
fn every_record() -> Vec<Record> {
    let mut records = Vec::new();
    for harness in Harness::ALL {
        let directory = payloads().join(harness.name());
        let entries =
            fs::read_dir(&directory).unwrap_or_else(|e| panic!("{}: {e}", directory.display()));
        for entry in entries {
            let path = entry.expect("a readable directory entry").path();
            if path.extension().and_then(|e| e.to_str()) != Some("json") {
                continue;
            }
            let json = fs::read_to_string(&path).expect("a readable fixture");
            let payload = parse_payload(harness, &json).expect("a parsed fixture");
            let mut state = SessionState::new();
            records.extend(derive(root(), &payload, &mut state));
            records.extend(derive(root(), &payload, &mut state));
        }
    }

    let mut state = SessionState::new();
    for payload in [
        claude_post("Grep", json!({"pattern": "derive"})),
        claude_post("Read", json!({"file_path": "src/lock.rs"})),
        claude_post("Read", json!({"file_path": "src/lock.rs"})),
        claude_bash("PostToolUse", "cargo test"),
        claude_bash("PostToolUse", "cargo test"),
        claude_bash("PreToolUse", "cargo test"),
        claude_bash("PreToolUse", "cargo test"),
        claude_post("Write", json!({"file_path": "src/lock.rs"})),
        claude_post("Edit", json!({"file_path": "src/lock.rs"})),
    ] {
        records.extend(derive(root(), &payload, &mut state));
    }
    records
        .into_iter()
        .map(|record| record.stamped("2026-09-09T12:00:00.402Z"))
        .collect()
}

#[test]
fn every_record_carries_the_envelope_and_its_kinds_own_attributes() {
    let records = every_record();
    assert!(records.len() > 20, "{}", records.len());

    for record in &records {
        let value: Value = serde_json::to_value(record).expect("a record serializes to an object");
        let object = value.as_object().expect("a record is a JSON object");
        let kind = record.kind.as_str();

        for key in ENVELOPE {
            assert!(object.contains_key(key), "{kind} has no {key}");
            assert!(!object[key].is_null(), "{kind} nulled {key}");
        }
        assert!(PINNED_KINDS.contains(&kind), "{kind} is not a pinned kind");
        assert_eq!(object["event.name"], EVENT_NAME);
        assert!(object["time"].as_str().is_some_and(|t| t.ends_with('Z')));
        assert!(object["plotplot.count"].as_u64().is_some_and(|c| c >= 1));
        assert!(object["plotplot.harness"].as_str().is_some());
        assert!(object["gen_ai.conversation.id"].as_str().is_some());

        let (_, required) = PER_KIND
            .iter()
            .find(|(name, _)| *name == kind)
            .unwrap_or_else(|| panic!("{kind} is not in the per-kind table"));
        for key in *required {
            assert!(object.contains_key(*key), "{kind} has no {key}");
        }

        let (_, path_required) = PATH_REQUIRED
            .iter()
            .find(|(name, _)| *name == kind)
            .unwrap_or_else(|| panic!("{kind} is not in the kinds table"));
        if *path_required {
            if !PATH_GAPS.contains(&kind) {
                assert!(
                    object.contains_key("plotplot.path.kind"),
                    "{kind} has no plotplot.path.kind"
                );
            }
        } else {
            assert!(
                !object.contains_key("plotplot.path"),
                "{kind} names a path the profile does not give it"
            );
        }
        if let Some(path) = object.get("plotplot.path").and_then(Value::as_str) {
            assert!(!path.starts_with('/'), "{kind}: {path}");
            assert!(!path.contains(".."), "{kind}: {path}");
            assert_eq!(
                object["plotplot.path.kind"],
                json!(path_kind(path).as_str()),
                "{kind}: {path}"
            );
        }
        if object.get("plotplot.path.kind") == Some(&json!("outside")) {
            assert!(!object.contains_key("plotplot.path"), "{kind}");
        }
    }
}

#[test]
fn every_kind_this_emitter_produces_is_covered_by_that_check() {
    let mut produced: Vec<&str> = every_record()
        .iter()
        .map(|record| record.kind.as_str())
        .collect();
    produced.sort_unstable();
    produced.dedup();
    assert_eq!(
        produced,
        [
            "context.compacted",
            "edit.churn",
            "file.reread",
            "search.fanout",
            "session.ended",
            "test.loop",
            "tool.denied",
            "tool.failed",
            "tool.retry",
        ]
    );
}

#[test]
fn the_pinned_tables_line_up_with_each_other() {
    for kind in PINNED_KINDS {
        assert!(PER_KIND.iter().any(|(name, _)| *name == kind), "{kind}");
        assert!(
            PATH_REQUIRED.iter().any(|(name, _)| *name == kind),
            "{kind}"
        );
    }
    assert_eq!(PINNED_KINDS.len(), PER_KIND.len());
    assert_eq!(PINNED_KINDS.len(), PATH_REQUIRED.len());
}

// -----------------------------------------------------------------------------------
// the pieces
// -----------------------------------------------------------------------------------

#[test]
fn a_payload_the_profile_cannot_key_says_why_rather_than_counting_zero_in_silence() {
    for harness in Harness::ALL {
        let json = json!({
            "hook_event_name": harness.before_tool_event(),
            "cwd": "/work/repo",
            "tool_name": "Write",
            "tool_input": {"file_path": "src/lock.rs"},
        })
        .to_string();
        let payload = parse_payload(harness, &json).expect("a parsed payload");

        let reason = unrecorded_reason(&payload)
            .unwrap_or_else(|| panic!("{harness}: a payload with no session_id names no reason"));
        assert!(reason.contains("session_id"), "{reason}");
        assert!(reason.contains("gen_ai.conversation.id"), "{reason}");
        assert!(reason.contains(harness.name()), "{reason}");
        assert!(reason.contains(harness.before_tool_event()), "{reason}");

        // And the count alone cannot say it: derive earns nothing either way.
        assert!(derive(root(), &payload, &mut SessionState::new()).is_empty());
        assert!(derive_denied(root(), &payload, "deny.no-verify").is_empty());
    }
}

#[test]
fn a_payload_the_profile_can_key_leaves_no_reason_to_report() {
    for (harness, name) in [
        (Harness::Claude, "PreToolUse"),
        (Harness::Claude, "SessionEnd"),
        (Harness::Gemini, "BeforeTool"),
        (Harness::Codex, "Stop"),
    ] {
        assert_eq!(
            unrecorded_reason(&fixture(harness, name)),
            None,
            "{harness}/{name}"
        );
    }
}

#[test]
fn emitting_a_payload_the_profile_cannot_key_writes_nothing_and_fails_at_nothing() {
    let temp = tempfile::tempdir().expect("a temporary root");
    let root = temp.path();
    let json = json!({
        "hook_event_name": "SessionEnd",
        "cwd": "/work/repo",
    })
    .to_string();
    let payload = parse_payload(Harness::Claude, &json).expect("a parsed payload");

    let clock = || "2026-09-09T12:00:00.402Z".to_owned();
    let written = emit(root, &payload, &clock).expect("emitting is not an error");
    assert_eq!(written, 0);
    assert!(!layout::friction_dir(root).exists(), "nothing was written");
    assert!(unrecorded_reason(&payload).is_some(), "and it says why");
}

#[test]
fn a_record_leaves_derive_unstamped_and_emit_stamps_it() {
    let mut state = SessionState::new();
    let records = derive(root(), &fixture(Harness::Claude, "SessionEnd"), &mut state);
    assert_eq!(records[0].time, "");
    let stamped = records[0].clone().stamped("2026-09-09T12:00:00.402Z");
    assert_eq!(stamped.time, "2026-09-09T12:00:00.402Z");
}

#[test]
fn the_system_clock_reads_utc_and_ends_in_z() {
    for (millis, expected) in [
        (0, "1970-01-01T00:00:00.000Z"),
        (-1, "1969-12-31T23:59:59.999Z"),
        (946_684_799_999, "1999-12-31T23:59:59.999Z"),
        (951_782_400_000, "2000-02-29T00:00:00.000Z"),
        (1_788_955_200_402, "2026-09-09T12:00:00.402Z"),
    ] {
        assert_eq!(rfc3339_from_unix_millis(millis), expected);
    }
    let now = SystemClock.rfc3339_utc();
    assert!(now.ends_with('Z'), "{now}");
    assert_eq!(now.len(), 24, "{now}");
    assert!(month_of(&now).is_ok(), "{now}");
}

#[test]
fn a_closure_is_a_clock_too() {
    let clock = || "2026-09-09T12:00:00.402Z".to_owned();
    assert_eq!(clock.rfc3339_utc(), "2026-09-09T12:00:00.402Z");
}

#[test]
fn the_month_comes_from_the_timestamp_and_a_broken_clock_is_an_error() {
    assert_eq!(
        month_of("2026-09-09T12:00:00.402Z").expect("a well-shaped timestamp"),
        "2026-09"
    );
    for broken in [
        "",
        "2026",
        "not a time",
        "2026/09/09T00:00:00Z",
        "2026-09-09T12:00:00",
    ] {
        assert!(month_of(broken).is_err(), "{broken}");
    }
}

#[test]
fn a_session_id_that_is_not_a_file_name_is_refused() {
    assert!(session_file_name("6f3c1b2a-8d47-4f0e-9b31-2a5c7e91d044").is_ok());
    for refused in [
        "",
        "../../etc/passwd",
        "a/b",
        ".hidden",
        "a b",
        &"x".repeat(129),
    ] {
        assert!(session_file_name(refused).is_err(), "{refused}");
    }
}

#[test]
fn a_path_kind_is_one_of_the_five() {
    for (path, kind) in [
        ("src/lock.rs", PathKind::Prod),
        ("notes/onboarding.md", PathKind::Prod),
        ("tests/faces.rs", PathKind::Test),
        ("src/spec/thing.rs", PathKind::Test),
        ("src/__tests__/thing.js", PathKind::Test),
        ("src/lock.test.ts", PathKind::Test),
        ("src/lock.spec.ts", PathKind::Test),
        ("docs/plans/stem.md", PathKind::Doc),
        ("docs/tend/stem.tend.html", PathKind::Doc),
        ("README.md", PathKind::Doc),
        ("notes.txt", PathKind::Doc),
        ("Cargo.toml", PathKind::Config),
        ("package.json", PathKind::Config),
        ("action.yml", PathKind::Config),
        (".gitignore", PathKind::Config),
        ("src/deep/config.toml", PathKind::Prod),
        ("garden.lock", PathKind::Prod),
    ] {
        assert_eq!(path_kind(path), kind, "{path}");
    }
}

// -----------------------------------------------------------------------------------
// the stem's own refusal
// -----------------------------------------------------------------------------------

#[test]
fn the_stems_own_refusal_earns_one_tool_denied_record_carrying_the_rule() {
    let payload = claude_bash("PreToolUse", "git commit --no-verify -m x");
    let records = derive_denied(root(), &payload, "deny.no-verify");

    assert_eq!(kinds(&records), ["tool.denied"]);
    assert_eq!(records[0].rule.as_deref(), Some("deny.no-verify"));
    assert_eq!(records[0].operation_name.as_deref(), Some("execute_tool"));
    assert_eq!(records[0].tool_name.as_deref(), Some("Bash"));
    assert_eq!(records[0].conversation_id, "6f3c1b2a");
    assert_eq!(records[0].count, 1);
    assert_eq!(records[0].event_name, EVENT_NAME);
}

#[test]
fn a_refused_write_carries_the_path_it_was_refused_for() {
    let payload = tool_payload(
        Harness::Claude,
        "PreToolUse",
        "Write",
        json!({ "file_path": "/work/repo/.githooks/pre-commit" }),
    );
    let records = derive_denied(root(), &payload, "deny.stem-owned-path");

    assert_eq!(records[0].path.as_deref(), Some(".githooks/pre-commit"));
    assert!(records[0].path_kind.is_some());
}

#[test]
fn a_refusal_the_profile_cannot_name_earns_no_record() {
    // No session id: the record would have no `gen_ai.conversation.id`, which the
    // profile requires non-null on every line.
    let json = r#"{"hook_event_name":"PreToolUse","cwd":"/work/repo","tool_name":"Bash"}"#;
    let payload = parse_payload(Harness::Claude, json).expect("a parsed payload");
    assert!(derive_denied(root(), &payload, "deny.no-verify").is_empty());

    // No tool: `gen_ai.tool.name` is required for this kind and cannot be invented.
    let json = r#"{"hook_event_name":"PreToolUse","session_id":"s","cwd":"/work/repo"}"#;
    let payload = parse_payload(Harness::Claude, json).expect("a parsed payload");
    assert!(derive_denied(root(), &payload, "deny.no-verify").is_empty());
}

#[test]
fn a_denied_record_carries_the_same_envelope_a_derived_one_does() {
    let payload = fixture(Harness::Claude, "PermissionDenied");
    let mut state = SessionState::new();
    let derived = derive(root(), &payload, &mut state);
    let denied = derive_denied(root(), &payload, "deny.no-verify");

    assert_eq!(kinds(&derived), kinds(&denied));
    assert_eq!(derived[0].harness, denied[0].harness);
    assert_eq!(derived[0].conversation_id, denied[0].conversation_id);
    assert_eq!(derived[0].model, denied[0].model);
    // The one difference: the vendor's own denial names no rule of ours, ours does.
    assert_eq!(derived[0].rule, None);
    assert_eq!(denied[0].rule.as_deref(), Some("deny.no-verify"));
}

#[test]
fn a_command_that_writes_is_never_read_as_a_read() {
    let mut state = SessionState::new();
    let payload = claude_bash("PostToolUse", "cat > src/lock.rs <<'EOF'\nhello\nEOF");
    assert!(derive(root(), &payload, &mut state).is_empty());
    assert!(derive(root(), &payload, &mut state).is_empty());
    assert!(state.reads.is_empty(), "{:?}", state.reads);
}

#[test]
fn the_state_survives_a_round_trip_through_its_file_shape() {
    let mut state = SessionState::new();
    derive(
        root(),
        &claude_post("Read", json!({"file_path": "src/lock.rs"})),
        &mut state,
    );
    let text = serde_json::to_string(&state).expect("a serializable state");
    let back: SessionState = serde_json::from_str(&text).expect("a readable state");
    assert_eq!(back, state);
    assert_eq!(
        serde_json::from_str::<SessionState>("{}").expect("an empty state"),
        SessionState::new()
    );
}

#[test]
fn a_corrupt_state_file_is_an_error_and_not_a_fresh_session() {
    let temp = tempfile::tempdir().expect("a temporary directory");
    let path = temp.path().join("state.json");
    fs::write(&path, "{ not json").expect("a written file");
    assert!(matches!(read_state(&path), Err(Error::Json { .. })));
    assert_eq!(
        read_state(&temp.path().join("absent.json")).expect("a fresh session"),
        SessionState::new()
    );
}
