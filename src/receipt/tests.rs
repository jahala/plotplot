//! The tests of `receipt` and its modules.

use super::attestation::*;
use super::drafting::*;
use super::evidence::*;
use super::*;
use std::collections::BTreeMap;
use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command;

use crate::clock::Now;
use crate::error::Error;
use crate::files;
use crate::friction::derivation::SessionState;
use crate::harness::Payload;
use crate::harness::{Harness, parse_payload};
use crate::plant::gitconfig;
use serde_json::{Value, json};

fn session_end(harness: Harness, extra: Value) -> Payload {
    let mut object = json!({
        "hook_event_name": harness.session_end_event(),
        "session_id": "6f3c1b2a",
        "cwd": "/work/repo",
    });
    if let (Some(object), Some(extra)) = (object.as_object_mut(), extra.as_object()) {
        for (key, value) in extra {
            object.insert(key.clone(), value.clone());
        }
    }
    parse_payload(harness, &object.to_string()).expect("a parsed payload")
}

fn value(draft: &Draft) -> Value {
    serde_json::to_value(draft).expect("a serializable draft")
}

#[test]
fn the_draft_names_the_fields_the_receipts_plan_spells() {
    let payload = session_end(Harness::Claude, json!({"model": "claude-opus-5"}));
    let draft = build(&payload, None, None).expect("a draft");
    let value = value(&draft);
    let object = value.as_object().expect("a draft is a JSON object");

    let mut keys: Vec<&str> = object.keys().map(String::as_str).collect();
    keys.sort_unstable();
    assert_eq!(
        keys,
        [
            "cost",
            "friction",
            "harness",
            "models",
            "principal",
            "sessions"
        ]
    );
    let mut cost: Vec<&str> = object["cost"]
        .as_object()
        .expect("cost is an object")
        .keys()
        .map(String::as_str)
        .collect();
    cost.sort_unstable();
    assert_eq!(
        cost,
        ["inputTokens", "outputTokens", "toolCalls", "wallSeconds"]
    );
    assert_eq!(object["harness"]["name"], "claude-code");
    assert_eq!(object["principal"], "cli");
    assert_eq!(object["models"], json!(["claude-opus-5"]));
    assert_eq!(object["sessions"], json!(["6f3c1b2a"]));
}

#[test]
fn every_harness_names_itself_as_the_profile_does() {
    for (harness, name) in [
        (Harness::Claude, "claude-code"),
        (Harness::Gemini, "gemini-cli"),
        (Harness::Codex, "codex-cli"),
    ] {
        let draft = build(&session_end(harness, json!({})), None, None).expect("a draft");
        assert_eq!(draft.harness.name, name);
    }
}

#[test]
fn a_payload_that_names_no_model_carries_no_models() {
    let draft = build(&session_end(Harness::Gemini, json!({})), None, None).expect("a draft");
    assert!(draft.models.is_empty());
    assert_eq!(value(&draft)["models"], json!([]));
}

#[test]
fn what_the_payload_is_silent_about_is_null_and_never_estimated() {
    let draft = build(&session_end(Harness::Claude, json!({})), None, None).expect("a draft");
    assert_eq!(draft.harness.version, None);
    assert_eq!(draft.cost.input_tokens, None);
    assert_eq!(draft.cost.output_tokens, None);
    assert_eq!(draft.cost.wall_seconds, None);
    assert!(draft.cost.tool_calls.is_empty());
    assert_eq!(draft.friction.summary, None);

    let value = value(&draft);
    for null in ["inputTokens", "outputTokens", "wallSeconds"] {
        assert!(value["cost"][null].is_null(), "{null}");
    }
    assert!(value["harness"]["version"].is_null());
    assert!(value["friction"]["summary"].is_null());
    assert_eq!(value["cost"]["toolCalls"], json!({}));
}

#[test]
fn a_payload_that_carries_its_version_and_its_usage_says_so() {
    let payload = session_end(
        Harness::Claude,
        json!({
            "harness_version": "2.1.265",
            "usage": {"input_tokens": 41_000, "output_tokens": 2_100},
        }),
    );
    let draft = build(&payload, None, None).expect("a draft");
    assert_eq!(draft.harness.version.as_deref(), Some("2.1.265"));
    assert_eq!(draft.cost.input_tokens, Some(41_000));
    assert_eq!(draft.cost.output_tokens, Some(2_100));
}

#[test]
fn the_friction_state_is_where_the_tool_counts_come_from() {
    let mut state = SessionState::new();
    state.tool_calls.insert("Bash".to_owned(), 41);
    state.tool_calls.insert("Edit".to_owned(), 12);
    let draft = build(
        &session_end(Harness::Claude, json!({})),
        Some(&state),
        Some("9c1d".to_owned()),
    )
    .expect("a draft");

    assert_eq!(draft.cost.tool_calls.get("Bash"), Some(&41));
    assert_eq!(draft.cost.tool_calls.get("Edit"), Some(&12));
    assert_eq!(
        draft.friction.summary,
        Some(Sha256Digest {
            sha256: "9c1d".to_owned()
        })
    );
    assert_eq!(
        value(&draft)["friction"]["summary"],
        json!({"sha256": "9c1d"})
    );
}

#[test]
fn a_payload_with_no_session_cannot_be_drafted() {
    let json = r#"{"hook_event_name":"SessionEnd","cwd":"/work/repo"}"#;
    let payload = parse_payload(Harness::Claude, json).expect("a parsed payload");
    assert!(matches!(
        build(&payload, None, None),
        Err(Error::Harness { .. })
    ));
}

#[test]
fn a_draft_survives_a_round_trip_through_its_file_shape() {
    let draft = build(
        &session_end(Harness::Claude, json!({"model": "claude-opus-5"})),
        None,
        None,
    )
    .expect("a draft");
    let text = serde_json::to_string(&draft).expect("a serializable draft");
    let back: Draft = serde_json::from_str(&text).expect("a readable draft");
    assert_eq!(back, draft);
}

// ------------------------------------------------------------------ the sealed receipt

/// A clock the test pins, so `createdAt` is a value rather than a moving target.
fn pinned() -> impl Now {
    || "2026-09-09T12:00:00.000Z".to_owned()
}

fn draft_of(session: &str, model: Option<&str>, tokens: Option<u64>) -> Draft {
    Draft {
        harness: DraftHarness {
            name: "claude-code".to_owned(),
            version: Some("2.1.265".to_owned()),
        },
        models: model.map(str::to_owned).into_iter().collect(),
        principal: PRINCIPAL_CLI.to_owned(),
        sessions: vec![session.to_owned()],
        cost: Cost {
            input_tokens: tokens,
            output_tokens: tokens,
            wall_seconds: None,
            tool_calls: BTreeMap::from([("Bash".to_owned(), 3)]),
        },
        friction: Friction {
            summary: Some(Sha256Digest {
                sha256: format!("{session}-digest"),
            }),
        },
    }
}

#[test]
fn a_github_url_in_any_of_gits_forms_is_the_same_subject() {
    for url in [
        "https://github.com/jahala/weeder",
        "https://github.com/jahala/weeder.git",
        "https://github.com/jahala/weeder/",
        "http://github.com/jahala/weeder.git",
        "https://jahala@github.com/jahala/weeder.git",
        "git@github.com:jahala/weeder.git",
        "git@github.com:jahala/weeder",
        "ssh://git@github.com/jahala/weeder.git",
        "git://github.com/jahala/weeder.git",
        "https://GitHub.com/jahala/weeder.git",
        "  https://github.com/jahala/weeder.git  ",
    ] {
        assert_eq!(canonical_url(url), "github.com/jahala/weeder", "{url}");
    }
}

#[test]
fn a_url_the_stem_cannot_shorten_honestly_is_the_url_as_given() {
    for url in [
        "https://gitlab.com/jahala/weeder.git",
        "https://example.invalid/jahala/fixture.git",
        "git@codeberg.org:jahala/weeder.git",
        // Under github.com, but not one repository.
        "https://github.com/jahala",
        "https://github.com/jahala/weeder/tree/main",
        // Not a url at all.
        "/srv/git/weeder.git",
        "weeder",
    ] {
        assert_eq!(canonical_url(url), url, "{url}");
    }
}

#[test]
fn a_commit_that_folded_no_draft_says_null_and_never_a_number() {
    let folded = fold(&[]);
    assert_eq!(folded.harness, None);
    assert_eq!(folded.models, None);
    assert_eq!(folded.principal, None);
    assert!(folded.sessions.is_empty());
    assert_eq!(folded.cost.input_tokens, None);
    assert_eq!(folded.cost.output_tokens, None);
    assert_eq!(folded.cost.wall_seconds, None);
    assert!(folded.cost.tool_calls.is_empty());
    assert_eq!(folded.friction.summary, None);
}

#[test]
fn folding_one_draft_carries_what_that_draft_said() {
    let folded = fold(&[draft_of("aaa", Some("claude-opus-5"), Some(1_000))]);
    assert_eq!(
        folded.harness.map(|it| it.name).as_deref(),
        Some("claude-code")
    );
    assert_eq!(
        folded.models.as_deref(),
        Some(["claude-opus-5".to_owned()].as_slice())
    );
    assert_eq!(folded.principal.as_deref(), Some("cli"));
    assert_eq!(folded.sessions, ["aaa"]);
    assert_eq!(folded.cost.input_tokens, Some(1_000));
    assert_eq!(folded.cost.tool_calls.get("Bash"), Some(&3));
}

#[test]
fn folding_two_drafts_adds_the_counts_and_keeps_each_session() {
    let folded = fold(&[
        draft_of("aaa", Some("claude-opus-5"), Some(1_000)),
        draft_of("bbb", Some("gpt-5"), Some(250)),
    ]);
    assert_eq!(folded.sessions, ["aaa", "bbb"]);
    assert_eq!(
        folded.models.as_deref(),
        Some(["claude-opus-5".to_owned(), "gpt-5".to_owned()].as_slice())
    );
    assert_eq!(folded.cost.input_tokens, Some(1_250));
    assert_eq!(folded.cost.tool_calls.get("Bash"), Some(&6));
}

#[test]
fn a_draft_that_reports_no_tokens_makes_the_total_unknown_rather_than_partial() {
    let folded = fold(&[
        draft_of("aaa", None, Some(1_000)),
        draft_of("bbb", None, None),
    ]);
    assert_eq!(folded.cost.input_tokens, None);
    assert_eq!(folded.cost.output_tokens, None);
    // What is known is still known: the tool counts are a sum of what was counted.
    assert_eq!(folded.cost.tool_calls.get("Bash"), Some(&6));
}

#[test]
fn drafts_that_named_no_model_leave_an_empty_list_and_not_a_null() {
    let folded = fold(&[draft_of("aaa", None, None)]);
    assert_eq!(folded.models, Some(Vec::new()));
}

#[test]
fn the_friction_digest_is_over_the_drafts_digests_in_order() {
    let first = draft_of("aaa", None, None);
    let second = draft_of("bbb", None, None);
    let one_way = fold(&[first.clone(), second.clone()]).friction.summary;
    let other_way = fold(&[second, first.clone()]).friction.summary;
    assert!(one_way.is_some());
    assert_ne!(one_way, other_way, "the order of the drafts is part of it");

    assert_eq!(
        fold(&[first]).friction.summary,
        Some(Sha256Digest {
            sha256: files::sha256("aaa-digest\n")
        })
    );
}

fn a_statement() -> Statement {
    statement(
        "github.com/jahala/weeder",
        "3f2a1b4c5d6e7f8091a2b3c4d5e6f708192a3b4c",
        "9c1d0f0e6a1b2c3d4e5f60718293a4b5c6d7e8f9",
        "2026-09-09T12:00:00.000Z",
        fold(&[draft_of("aaa", Some("claude-opus-5"), Some(10))]),
        vec!["src/lib.rs".to_owned()],
        Verification {
            weeder: None,
            tend2: Vec::new(),
            pleach: None,
            commands: Vec::new(),
        },
    )
}

/// The keys of a pretty-printed object's body, in the order they were written. `Value`
/// is a sorted map, so only the bytes can answer the question §3 asks.
fn written_keys(text: &str, indent: usize) -> Vec<String> {
    let prefix = " ".repeat(indent);
    text.lines()
        .filter_map(|line| {
            let rest = line.strip_prefix(&prefix)?.strip_prefix('"')?;
            if rest.starts_with(' ') {
                return None;
            }
            Some(rest.split_once("\":")?.0.to_owned())
        })
        .collect()
}

#[test]
fn the_statement_is_written_in_the_plans_key_order() {
    let text = serde_json::to_string_pretty(&a_statement()).expect("a statement");
    assert_eq!(
        written_keys(&text, 2),
        ["_type", "subject", "predicateType", "predicate"]
    );
    assert_eq!(
        written_keys(&text, 4),
        [
            "producer",
            "createdAt",
            "harness",
            "models",
            "principal",
            "sessions",
            "conductor",
            "changed",
            "verification",
            "cost",
            "friction"
        ]
    );
}

#[test]
fn a_statement_survives_a_round_trip_through_its_note() {
    let statement = a_statement();
    let note = note_text(&statement).expect("a note");
    let (bytes, digest) = split_note(&note).expect("a note splits");
    assert_eq!(files::sha256(bytes.as_bytes()), digest);
    let back: Statement = serde_json::from_str(bytes).expect("a readable statement");
    assert_eq!(back, statement);
}

#[test]
fn the_hashed_bytes_are_everything_above_the_last_line() {
    let note = note_text(&a_statement()).expect("a note");
    let (bytes, _) = split_note(&note).expect("a note splits");
    assert!(bytes.ends_with("}\n"), "{bytes}");
    assert_eq!(note.lines().count(), bytes.lines().count() + 1);
    assert!(note.ends_with('\n'));
}

#[test]
fn a_note_with_no_digest_line_does_not_split() {
    assert!(split_note("{}\n").is_none());
    assert!(split_note("{}\nnot a digest line\n").is_none());
    assert!(split_note("").is_none());
}

#[test]
fn two_statements_that_differ_only_in_when_they_were_sealed_are_the_same_receipt() {
    let existing = a_statement();
    let mut fresh = existing.clone();
    fresh.predicate.created_at = "2027-01-01T00:00:00.000Z".to_owned();
    assert!(same_but_for_the_moment(&existing, &fresh));

    fresh.predicate.changed.push("src/other.rs".to_owned());
    assert!(!same_but_for_the_moment(&existing, &fresh));
}

#[test]
fn a_stamp_is_an_added_ticked_line_in_a_loop_and_nothing_else() {
    let diff = concat!(
        "diff --git a/docs/tend/rules-block.tend.html b/docs/tend/rules-block.tend.html\n",
        "--- a/docs/tend/rules-block.tend.html\n",
        "+++ b/docs/tend/rules-block.tend.html\n",
        "@@ -1,3 +1,3 @@\n",
        "-- [ ] (code) the third check · rules.sh three\n",
        "+- [x] (code) the third check · rules.sh three @9853abb · by cli\n",
        "+- [ ] (code) a fourth check nobody stamped · rules.sh four\n",
        "+a plain added line mentioning [x] and @9853abb outside a check\n",
        "diff --git a/README.md b/README.md\n",
        "--- a/README.md\n",
        "+++ b/README.md\n",
        "+- [x] a ticked line in a file that is not a loop @9853abb\n",
    );
    let added = added_stamp_lines(diff);
    assert_eq!(added.len(), 1, "{added:?}");
    assert_eq!(added[0].0, "docs/tend/rules-block.tend.html");
    assert!(added[0].1.contains("the third check"));
}

#[test]
fn a_stamps_sha_is_the_first_at_token_that_could_be_one() {
    assert_eq!(stamp_sha("- [x] a · b @9853abb · by cli"), Some("9853abb"));
    assert_eq!(stamp_sha("- [x] a @jahala · b @9853abb"), Some("9853abb"));
    assert_eq!(stamp_sha("- [x] a · b"), None);
    assert_eq!(stamp_sha("- [x] a @zzz"), None);
}

#[test]
fn a_check_is_addressed_the_way_the_verifier_was_called() {
    let file = concat!(
        "## Tests\n",
        "- [ ] (code) one · a.sh\n",
        "- [x] (code) two · b.sh @1234abc\n",
        "- [ ] (code) three · c.sh\n",
        "\n",
        "## Tried\n",
        "- 2026-09-09 a Tried line is not a check\n",
    );
    assert_eq!(
        check_id(
            "docs/tend/rules-block.tend.html",
            "- [x] (code) two · b.sh @1234abc",
            file
        )
        .as_deref(),
        Some("rules-block:c2")
    );
    assert_eq!(
        check_id("docs/tend/rules-block.tend.html", "- [x] absent", file),
        None
    );
    assert_eq!(
        loop_name("docs/tend/rules-block.tend.html"),
        Some("rules-block")
    );
    assert_eq!(loop_name("docs/tend/loop.css"), None);
}

// ------------------------------------------------------------- against a real repository

fn git(root: &Path, args: &[&str]) -> String {
    let output = Command::new("git")
        .arg("-C")
        .arg(root)
        .args(args)
        .output()
        .expect("git runs on the build machine");
    assert!(
        output.status.success(),
        "git {}: {}",
        args.join(" "),
        String::from_utf8_lossy(&output.stderr)
    );
    String::from_utf8_lossy(&output.stdout).trim().to_owned()
}

/// A repository with one commit and an origin, which is the least a receipt needs.
fn repository(origin: Option<&str>) -> (tempfile::TempDir, PathBuf) {
    let tmp = tempfile::tempdir().expect("a temp directory");
    let root = tmp.path().join("repo");
    fs::create_dir_all(&root).expect("the repository directory");
    git(tmp.path(), &["init", "-q", "repo"]);
    git(&root, &["config", "user.email", "unit@plotplot.invalid"]);
    git(&root, &["config", "user.name", "plotplot unit"]);
    if let Some(origin) = origin {
        git(&root, &["remote", "add", "origin", origin]);
    }
    fs::write(root.join("README.md"), "# unit\n").expect("a file to commit");
    git(&root, &["add", "-A"]);
    git(&root, &["commit", "-q", "-m", "one"]);
    (tmp, root)
}

#[test]
fn the_subject_digests_are_the_ones_git_holds() {
    let (_tmp, root) = repository(Some("https://github.com/jahala/fixture.git"));
    let sealed = seal(&root, "HEAD", &pinned()).expect("a sealed receipt");
    assert_eq!(sealed.outcome, Sealed::Written);

    let note = read_note(&root, &sealed.commit)
        .expect("git answers")
        .expect("a note");
    let (bytes, _) = split_note(&note).expect("a note splits");
    let statement: Statement = serde_json::from_str(bytes).expect("a statement");
    let subject = statement.subject.first().expect("one subject");
    assert_eq!(subject.name, "github.com/jahala/fixture");
    assert_eq!(
        subject.digest.git_commit,
        git(&root, &["rev-parse", "HEAD"])
    );
    assert_eq!(
        subject.digest.git_tree,
        git(&root, &["rev-parse", "HEAD^{tree}"])
    );
    assert_eq!(statement.predicate.created_at, "2026-09-09T12:00:00.000Z");
}

#[test]
fn sealing_the_same_commit_twice_changes_nothing() {
    let (_tmp, root) = repository(Some("https://github.com/jahala/fixture.git"));
    let first = seal(&root, "HEAD", &pinned()).expect("a sealed receipt");
    let before = read_note(&root, &first.commit).expect("git answers");

    // A clock that moved: only `createdAt` differs, and that is not a new receipt.
    let later = || "2027-01-01T00:00:00.000Z".to_owned();
    let second = seal(&root, "HEAD", &later).expect("a second seal");
    assert_eq!(second.outcome, Sealed::Unchanged);
    assert_eq!(
        read_note(&root, &first.commit).expect("git answers"),
        before
    );
}

#[test]
fn a_sealed_commit_verifies_and_a_bare_one_does_not() {
    let (_tmp, root) = repository(Some("https://github.com/jahala/fixture.git"));
    let commit = commit_of(&root, "HEAD").expect("a commit");
    assert_eq!(
        check(&root, &commit, false).expect("git answers"),
        Verdict::Missing
    );

    seal(&root, "HEAD", &pinned()).expect("a sealed receipt");
    assert_eq!(
        check(&root, &commit, false).expect("git answers"),
        Verdict::Ok
    );
    assert_eq!(
        check(&root, &commit, true).expect("git answers"),
        Verdict::Unsigned
    );
}

#[test]
fn a_repository_with_no_origin_is_refused_rather_than_named_after_this_machine() {
    let (_tmp, root) = repository(None);
    match seal(&root, "HEAD", &pinned()) {
        Err(Error::Receipt { problem, .. }) => {
            assert!(problem.contains("origin"), "{problem}");
        }
        other => panic!("expected a refusal, got {other:?}"),
    }
}

#[test]
fn a_revision_git_does_not_know_is_a_git_error_and_never_a_panic() {
    let (_tmp, root) = repository(Some("https://github.com/jahala/fixture.git"));
    assert!(matches!(
        commit_of(&root, "no-such-revision"),
        Err(Error::Git { .. })
    ));
    assert!(matches!(
        commits(&root, None, Some("no..such")),
        Err(Error::Git { .. })
    ));
}

#[test]
fn the_note_a_seal_wrote_is_the_note_git_hands_back() {
    let (_tmp, root) = repository(Some("git@github.com:jahala/fixture.git"));
    let sealed = seal(&root, "HEAD", &pinned()).expect("a sealed receipt");
    let held = read_note(&root, &sealed.commit)
        .expect("git answers")
        .expect("a note");
    let shown = git(
        &root,
        &[
            "notes",
            "--ref",
            gitconfig::RECEIPTS_REF,
            "show",
            &sealed.commit,
        ],
    );
    assert_eq!(held.trim_end(), shown);
    assert!(held.ends_with('\n'), "the note ends with one newline");
}
