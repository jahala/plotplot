//! `plotplot status`, driven as the binary an owner runs, with a `hedge` on its PATH that is a
//! script printing what the real one prints. `scripts/fit/stem.sh status` runs the real hedge.

use std::os::unix::fs::PermissionsExt;
use std::path::Path;

use assert_cmd::Command;

/// One question as `hedge list --json` answers it: the contracts' own request fixture, with the
/// digest hedge adds.
fn listing() -> String {
    let fixture = Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("contracts/fixtures/request/valid-request-question.json");
    let text = std::fs::read_to_string(&fixture).expect("the contracts' request fixture");
    let mut request: serde_json::Value = serde_json::from_str(&text).expect("JSON");
    request["digest"] = "ab".repeat(32).into();
    serde_json::json!({
        "ok": true, "cap": 5, "open": 1, "more": 0, "expired": 0, "forged": [],
        "uses_missing": [], "unreadable": [], "shown": [request],
    })
    .to_string()
}

/// `plotplot status` with `hedge` as the only program on its PATH, or with none.
fn status(hedge: Option<&str>) -> std::process::Output {
    let tmp = tempfile::tempdir().expect("a temp directory");
    if let Some(script) = hedge {
        let program = tmp.path().join("hedge");
        std::fs::write(&program, script).expect("the script");
        std::fs::set_permissions(&program, std::fs::Permissions::from_mode(0o755))
            .expect("the script can run");
    }
    Command::cargo_bin("plotplot")
        .expect("the plotplot binary is built")
        .current_dir(tmp.path())
        .env("PATH", tmp.path())
        .arg("status")
        .output()
        .expect("the binary runs")
}

#[test]
fn the_question_hedge_lists_is_shown_with_the_command_that_answers_it() {
    let output = status(Some(&format!(
        "#!/bin/sh\n[ \"$*\" = 'list --json' ] || exit 9\nprintf '%s' '{}'\n",
        listing().replace('\'', "'\\''")
    )));
    let stdout = String::from_utf8_lossy(&output.stdout);
    assert_eq!(output.status.code(), Some(0), "{output:?}");
    assert!(stdout.starts_with("1 question waits for you\n"), "{stdout}");
    assert!(
        stdout.contains("  to answer: hedge answer abababababab <"),
        "{stdout}"
    );
}

#[test]
fn without_hedge_it_answers_three_and_claims_nothing_about_the_queue() {
    let output = status(None);
    assert_eq!(output.status.code(), Some(3), "{output:?}");
    assert!(output.stdout.is_empty(), "{output:?}");
    assert_eq!(
        String::from_utf8_lossy(&output.stderr),
        "what waits for you is not known: hedge keeps the queue, and it is not on PATH\n"
    );
}

#[test]
fn a_hedge_that_fails_is_quoted_and_answers_three() {
    let output = status(Some("#!/bin/sh\necho 'no queue here' >&2\nexit 2\n"));
    assert_eq!(output.status.code(), Some(3), "{output:?}");
    assert!(output.stdout.is_empty(), "{output:?}");
    assert!(
        String::from_utf8_lossy(&output.stderr).contains("no queue here"),
        "{output:?}"
    );
}
