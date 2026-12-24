//! The tests of `init` and its modules.

use super::choice::*;
use super::gate::*;
use super::on_github::*;
use super::*;
use std::collections::BTreeMap;
use std::path::Path;

use crate::cli::Profile;
use crate::harness::Harness;
use crate::{files, layout, lock, manifest};

fn judges(names: &[&str]) -> BTreeMap<String, lock::Judge> {
    names
        .iter()
        .map(|name| {
            (
                (*name).to_owned(),
                lock::Judge {
                    version: "0.1.0".to_owned(),
                    npm: None,
                    platforms: BTreeMap::new(),
                    git: None,
                    extra: BTreeMap::new(),
                },
            )
        })
        .collect()
}

const TEMPLATE: &str = "\
season = \"2026.09\"

[judges.tend]
version = \"1.0.0\"
npm = \"@plotplot/tend\"

[judges.weeder]
version = \"0.1.0\"

[judges.weeder.platforms.\"aarch64-apple-darwin\"]
url = \"https://example.invalid/weeder.tar.gz\"
sha256 = \"11a1cdbb1f2a4d2ff53f3f0d2ae0ff9d1a2c4f81ec4d5ba9b30f5a4c9e17d2b6\"
";

#[test]
fn the_minimal_profile_is_weeder_alone() {
    let beds = chosen_beds(
        Profile::Minimal,
        None,
        &judges(&["tend", "tilth", "weeder"]),
    )
    .expect("a bed list");
    assert_eq!(beds, vec!["weeder".to_owned()]);
}

#[test]
fn the_full_profile_is_every_judge_the_lock_pins() {
    let beds = chosen_beds(Profile::Full, None, &judges(&["tend", "tilth", "weeder"]))
        .expect("a bed list");
    assert_eq!(beds, vec!["tend", "tilth", "weeder"]);
}

#[test]
fn the_beds_list_overrides_either_profile() {
    for profile in [Profile::Minimal, Profile::Full] {
        let requested = ["tilth".to_owned()];
        let beds = chosen_beds(profile, Some(&requested), &judges(&["tilth", "weeder"]))
            .expect("a bed list");
        assert_eq!(beds, vec!["tilth".to_owned()], "{profile:?}");
    }
}

#[test]
fn a_bed_the_lock_does_not_pin_is_refused_and_names_what_is_pinned() {
    let error = chosen_beds(
        Profile::Minimal,
        Some(&["petals".to_owned()]),
        &judges(&["tilth", "weeder"]),
    )
    .expect_err("petals is not pinned");
    let message = error.to_string();
    assert!(message.starts_with("petals: "), "{message}");
    assert!(message.contains("tilth, weeder"), "{message}");
}

#[test]
fn the_minimal_profile_refuses_a_lock_that_pins_no_weeder() {
    let error = chosen_beds(Profile::Minimal, None, &judges(&["tilth"]))
        .expect_err("the minimal profile plants weeder");
    assert!(error.to_string().starts_with("weeder: "), "{error}");
}

#[test]
fn filtering_keeps_the_chosen_judges_and_the_season() {
    let filtered = filter_lock(TEMPLATE, Path::new("template.lock"), &["weeder".to_owned()])
        .expect("a filtered lock");
    let lock = lock::parse_lock(&filtered).expect("the filtered lock is a lock");
    assert_eq!(lock.season, "2026.09");
    assert_eq!(lock.judges.keys().collect::<Vec<_>>(), vec!["weeder"]);
    assert_eq!(
        lock.judges["weeder"].platforms["aarch64-apple-darwin"].sha256,
        "11a1cdbb1f2a4d2ff53f3f0d2ae0ff9d1a2c4f81ec4d5ba9b30f5a4c9e17d2b6"
    );
}

#[test]
fn filtering_the_same_template_twice_gives_the_same_bytes() {
    let once = filter_lock(TEMPLATE, Path::new("t.lock"), &["weeder".to_owned()])
        .expect("a filtered lock");
    let twice =
        filter_lock(&once, Path::new("t.lock"), &["weeder".to_owned()]).expect("a filtered lock");
    assert_eq!(once, twice);
}

#[test]
fn filtering_to_nothing_is_refused_by_the_contracts() {
    let error = filter_lock(TEMPLATE, Path::new("t.lock"), &[])
        .expect_err("a lock pins at least one judge");
    assert!(error.to_string().contains(lock::SCHEMA_REFUSED), "{error}");
}

#[test]
fn a_template_that_is_not_a_lock_is_refused_and_names_the_template() {
    let error = filter_lock("season = 3", Path::new("t.lock"), &["weeder".to_owned()])
        .expect_err("no judges table");
    assert!(error.to_string().starts_with("t.lock: "), "{error}");
}

#[test]
fn the_harness_flag_is_taken_as_given_and_stays_in_one_order() {
    let detected = Detected::default();
    assert_eq!(
        chosen(Some(&[Harness::Codex, Harness::Claude]), &detected),
        vec![Harness::Claude, Harness::Codex]
    );
}

#[test]
fn with_no_flag_what_was_detected_is_what_is_planted() {
    let detected = Detected {
        on_path: vec![Harness::Codex],
        configured: vec![Harness::Gemini],
    };
    assert_eq!(
        chosen(None, &detected),
        vec![Harness::Gemini, Harness::Codex]
    );
    assert!(chosen(None, &Detected::default()).is_empty());
}

#[test]
fn the_repository_takes_its_remotes_name_over_its_directorys() {
    assert_eq!(
        repository_name(
            Path::new("/home/someone/work/a-clone-called-otherwise"),
            Some("https://github.com/jahala/plotplot.git")
        )
        .expect("a name"),
        "plotplot",
        "a workspace clone is the repository its remote names"
    );
    assert_eq!(
        repository_name(
            Path::new("/work/plotplot"),
            Some("git@github.com:jahala/weeder.git")
        )
        .expect("a name"),
        "weeder"
    );
}

#[test]
fn without_a_remote_the_repository_takes_its_directorys_name() {
    assert_eq!(
        repository_name(Path::new("/work/My Repo"), None).expect("a name"),
        "my-repo"
    );
    assert_eq!(
        repository_name(Path::new("/work/plotplot"), None).expect("a name"),
        "plotplot"
    );
}

#[test]
fn a_remote_that_is_not_a_manifest_name_falls_to_the_directory() {
    assert_eq!(
        repository_name(
            Path::new("/work/plotplot"),
            Some("https://example.invalid/2026.git")
        )
        .expect("a name"),
        "plotplot"
    );
}

#[test]
fn a_directory_name_that_is_not_a_manifest_name_falls_to_the_remote() {
    assert_eq!(
        repository_name(
            Path::new("/work/2026"),
            Some("https://github.com/jahala/plotplot.git")
        )
        .expect("a name"),
        "plotplot"
    );
    assert_eq!(
        repository_name(
            Path::new("/work/2026"),
            Some("git@github.com:jahala/weeder.git")
        )
        .expect("a name"),
        "weeder"
    );
}

#[test]
fn a_repository_neither_source_can_name_is_refused_rather_than_guessed() {
    let error =
        repository_name(Path::new("/work/2026"), None).expect_err("no name the contracts accept");
    assert!(error.to_string().contains("2026"), "{error}");
    assert!(error.to_string().contains("garden.json"), "{error}");
}

#[test]
fn the_repositorys_own_manifest_is_what_the_contracts_call_a_repository() {
    let document = repository_manifest("plotplot");
    manifest::validate_repository(&document).expect("the contracts accept it");
    let value: serde_json::Value = serde_json::from_str(&document).expect("JSON");
    assert_eq!(value["name"], "plotplot");
    assert_eq!(value["kind"], serde_json::json!(["repository"]));
}

#[test]
fn the_repositorys_own_manifest_is_never_a_bed() {
    let document = repository_manifest("plotplot");
    let error = manifest::parse_manifest(&document).expect_err("not a bed");
    assert!(
        error.to_string().contains(manifest::REPOSITORY_NOT_A_BED),
        "{error}"
    );
}

#[test]
fn the_workflow_runs_the_strict_check_on_a_pull_request_and_on_a_hosted_runner() {
    let workflow = workflow(false);
    // pull_request_target runs the base branch's copy of this file, so a pull request
    // that edits the gate is still judged by the gate it edits (jahala/stem-prt-scratch,
    // recorded on the stem loop). pull_request would run the pull request's own copy.
    assert!(
        workflow.contains("on:\n  pull_request_target:\n"),
        "{workflow}"
    );
    assert!(!workflow.contains("\n  pull_request:\n"), "{workflow}");
    assert!(workflow.contains("runs-on: ubuntu-latest"), "{workflow}");
    assert!(!workflow.contains("self-hosted"), "{workflow}");
    assert_eq!(
        workflow.matches("runs-on:").count(),
        1,
        "one job, one runner: {workflow}"
    );
}

#[test]
fn the_workflow_judges_the_range_from_where_the_pull_request_left_its_base() {
    for text in [workflow(false), workflow(true)] {
        // The base commit reaches the shell from the event, through the environment,
        // never spliced into the script; checkout already fetched every branch.
        assert!(
            text.contains("          BASE_SHA: ${{ github.event.pull_request.base.sha }}\n"),
            "{text}"
        );
        assert!(!text.contains("git fetch"), "{text}");
        // An assignment, so a merge base git cannot find stops the step under bash -e
        // rather than handing the stem an empty ref.
        assert!(
            text.contains("          base=\"$(git merge-base \"$BASE_SHA\" HEAD)\"\n"),
            "{text}"
        );
        assert!(
            text.contains("          echo \"base=$base\" >> \"$GITHUB_OUTPUT\"\n"),
            "{text}"
        );
        // The judges are the ones the base's lock pins, resolved before the check, and
        // the check is handed the same range.
        let resolve = text
            .find("        run: plotplot lock verify --base \"$BASE\"\n")
            .unwrap_or_else(|| panic!("no step resolves the base's judges: {text}"));
        let check = text
            .find("        run: plotplot check --strict --base \"$BASE\"\n")
            .unwrap_or_else(|| panic!("no step checks the range: {text}"));
        assert!(resolve < check, "{text}");
        assert_eq!(
            text.matches("          BASE: ${{ steps.range.outputs.base }}\n")
                .count(),
            2,
            "{text}"
        );
        assert!(!text.contains("run: plotplot lock verify\n"), "{text}");
    }
}

#[test]
fn the_workflows_job_is_named_the_check_the_ruleset_requires() {
    for text in [workflow(false), workflow(true)] {
        assert!(
            text.contains(&format!(
                "\n  {check}:\n    name: {check}\n",
                check = platform::REQUIRED_CHECK
            )),
            "{text}"
        );
        // The command the job runs may change without touching the ruleset; it is a step.
        assert!(
            text.contains("      - name: plotplot check --strict\n"),
            "{text}"
        );
        assert!(
            !text.contains("    name: plotplot check --strict\n"),
            "{text}"
        );
    }
}

#[test]
fn the_workflow_never_runs_the_pull_requests_code() {
    for text in [workflow(false), workflow(true)] {
        // The pull request's merge commit is checked out as data, with no credential
        // left behind for anything that runs after.
        assert!(
            text.contains(
                "          ref: refs/pull/${{ github.event.pull_request.number }}/merge\n"
            ),
            "{text}"
        );
        assert!(
            text.contains("          persist-credentials: false\n"),
            "{text}"
        );
        // Nothing builds or reads a toolchain from the pull request's tree: no build of
        // the checkout, no `rustup toolchain install` reading its rust-toolchain.toml,
        // and the stem is installed in the runner's own temporary directory.
        assert!(!text.contains("--path ."), "{text}");
        assert!(!text.contains("rustup"), "{text}");
        let plant = text
            .split("      - name: plant the stem\n")
            .nth(1)
            .and_then(|rest| rest.split("\n\n").next())
            .unwrap_or_else(|| panic!("no plant step: {text}"));
        assert!(
            plant.contains("        working-directory: ${{ runner.temp }}\n"),
            "{plant}"
        );
    }
}

#[test]
fn the_stems_own_repository_builds_the_stem_its_base_branch_holds() {
    let own = workflow(true);
    assert!(
        own.contains(
            "        run: cargo install --locked --git https://github.com/jahala/plotplot --rev \"$BASE_SHA\" plotplot\n"
        ),
        "{own}"
    );
    let other = workflow(false);
    assert!(
        other.contains("cargo install --locked --git https://github.com/jahala/plotplot plotplot"),
        "{other}"
    );
    assert!(other.contains("while the umbrella is public"), "{other}");
    for text in [&own, &other] {
        assert!(text.contains("runs-on: ubuntu-latest"), "{text}");
        assert!(!text.contains("self-hosted"), "{text}");
        assert!(text.contains("plotplot check --strict"), "{text}");
        // The step's lines sit where YAML wants them: every `run:` under a step is
        // indented eight spaces, and none of the step's lines lost its indentation.
        for line in text.lines().filter(|line| line.contains("cargo install")) {
            assert!(line.starts_with("        run: "), "{line:?}");
        }
        assert!(!text.contains("\nrun:"), "{text}");
        assert!(!text.contains("\n# This repository"), "{text}");
    }
}

#[test]
fn a_repository_is_the_stems_own_when_its_cargo_package_is_plotplot() {
    let root = tempfile::tempdir().expect("a temp root");
    assert!(!is_stems_own(root.path()).expect("no Cargo.toml is a plain answer"));
    std::fs::write(
        root.path().join("Cargo.toml"),
        "[package]\nname = \"weeder\"\nversion = \"0.1.0\"\n",
    )
    .expect("a manifest");
    assert!(!is_stems_own(root.path()).expect("another package is a plain answer"));
    std::fs::write(
        root.path().join("Cargo.toml"),
        "[package]\nname = \"plotplot\"\nversion = \"0.1.0\"\n",
    )
    .expect("the stem's manifest");
    assert!(is_stems_own(root.path()).expect("the stem's own"));
    std::fs::write(root.path().join("Cargo.toml"), "not = [toml").expect("garbage");
    assert!(!is_stems_own(root.path()).expect("garbage is not the stem's"));
}

#[test]
fn writing_the_same_bytes_twice_changes_nothing_the_second_time() {
    let tmp = tempfile::tempdir().expect("a temp directory");
    let path = tmp.path().join("deep/inside/file.txt");
    assert!(files::write_if_changed(&path, b"one").expect("a write"));
    assert!(!files::write_if_changed(&path, b"one").expect("a write"));
    assert!(files::write_if_changed(&path, b"two").expect("a write"));
    assert_eq!(std::fs::read(&path).expect("the file"), b"two");
}

#[test]
fn a_harness_is_detected_by_an_executable_on_the_given_path() {
    let tmp = tempfile::tempdir().expect("a temp directory");
    let bin = tmp.path().join("bin");
    std::fs::create_dir_all(&bin).expect("a bin directory");
    let gemini = bin.join("gemini");
    std::fs::write(&gemini, "#!/bin/sh\n").expect("a file");
    files::make_executable(&gemini).expect("the bit");
    // A file with no executable bit is not a CLI on the path.
    std::fs::write(bin.join("codex"), "#!/bin/sh\n").expect("a file");

    let root = tmp.path().join("repo");
    std::fs::create_dir_all(root.join(".codex")).expect("a project directory");

    let detected = detect(&root, Some(bin.as_os_str()));
    assert_eq!(detected.on_path, vec![Harness::Gemini]);
    assert_eq!(detected.configured, vec![Harness::Codex]);
    assert_eq!(
        chosen(None, &detected),
        vec![Harness::Gemini, Harness::Codex]
    );
}

#[test]
fn with_no_search_path_nothing_is_found_on_it() {
    let tmp = tempfile::tempdir().expect("a temp directory");
    let detected = detect(tmp.path(), None);
    assert!(detected.on_path.is_empty());
}

// ------------------------------------------------------------------ --github

use crate::platform::gh::recorded::Recorded;
use crate::platform::{Unapplied, Unreachable};
use crate::process::Ran;

const GITHUB: &str = "https://github.com/example-owner/example-repo.git";
const LIST: &str = "repos/example-owner/example-repo/rulesets";
const REPOSITORY: &str = "repos/example-owner/example-repo";
const ON_MASTER: &str =
    "repos/example-owner/example-repo/contents/.github/workflows/plotplot-check.yml?ref=master";

/// A gh whose default branch is master, holding `workflow` there.
fn on_master(workflow: &str) -> Recorded {
    Recorded::default()
        .answer("GET", REPOSITORY, r#"{"default_branch":"master"}"#)
        .raw_answer(ON_MASTER, workflow)
}

/// The workflow master held before the job was renamed: the job `check`, reporting
/// `plotplot check --strict` (jahala/plotplot issue 33).
fn before_the_rename() -> String {
    let old = workflow(true)
        .replace("\n  garden:\n", "\n  check:\n")
        .replace("    name: garden\n", "    name: plotplot check --strict\n");
    assert_ne!(old, workflow(true));
    old
}

/// What `report` wrote on each stream, and the code it answered.
fn reported(planted: &Planted, stop: Option<&GithubStop>) -> (i32, String, String) {
    let mut stdout = Vec::new();
    let mut stderr = Vec::new();
    let code = report(planted, stop, &mut stdout, &mut stderr);
    (
        code,
        String::from_utf8(stdout).expect("utf-8"),
        String::from_utf8(stderr).expect("utf-8"),
    )
}

#[test]
fn github_writes_the_region_then_applies_the_ruleset_and_names_both() {
    let root = tempfile::tempdir().expect("a temp root");
    let gh =
        on_master(&workflow(true))
            .answer("GET", LIST, "[]")
            .answer("POST", LIST, r#"{"id":41}"#);
    let mut planted = Planted::default();

    let stop = github(root.path(), Some(GITHUB), Some(&gh), &mut planted);
    assert!(stop.is_none(), "{stop:?}");
    // The gate on the default branch is read before the ruleset is touched.
    let calls: Vec<(String, String)> = gh
        .calls()
        .into_iter()
        .map(|(method, path, _)| (method, path))
        .collect();
    assert_eq!(
        calls,
        [
            ("GET".to_owned(), REPOSITORY.to_owned()),
            ("RAW".to_owned(), ON_MASTER.to_owned()),
            ("GET".to_owned(), LIST.to_owned()),
            ("POST".to_owned(), LIST.to_owned()),
        ]
    );
    assert_eq!(
        planted.changed,
        [
            layout::CODEOWNERS.to_owned(),
            "ruleset \"plotplot: the default branch\" applied on example-owner/example-repo"
                .to_owned(),
        ]
    );
    let codeowners = std::fs::read_to_string(layout::codeowners(root.path())).expect("CODEOWNERS");
    assert!(
        codeowners.contains("/garden.lock @example-owner\n"),
        "{codeowners}"
    );

    // The second run: the region is already there and the ruleset already says this.
    let gh = on_master(&workflow(true))
        .answer(
            "GET",
            LIST,
            r#"[{"id":41,"name":"plotplot: the default branch"}]"#,
        )
        .answer(
            "GET",
            "repos/example-owner/example-repo/rulesets/41",
            &crate::platform::ruleset::ruleset_body(),
        );
    let mut again = Planted::default();
    assert!(github(root.path(), Some(GITHUB), Some(&gh), &mut again).is_none());
    assert!(again.changed.is_empty(), "{:?}", again.changed);
    assert!(gh.writes().is_empty(), "{:?}", gh.calls());
    assert_eq!(
        reported(&again, None),
        (PLANTED, "nothing to do\n".to_owned(), String::new())
    );
}

#[test]
fn a_failing_call_prints_ghs_own_words_after_the_changed_lines_and_answers_failed() {
    let root = tempfile::tempdir().expect("a temp root");
    let gh = on_master(&workflow(true)).answer("GET", LIST, "[]").ran(
        "POST",
        LIST,
        Ran {
            code: 1,
            stdout: "{\"message\":\"Resource not accessible by integration\",\"status\":\"403\"}"
                .to_owned(),
            stderr: "gh: Resource not accessible by integration (HTTP 403)\n".to_owned(),
        },
    );
    let mut planted = Planted {
        changed: vec!["AGENTS.md".to_owned()],
        notes: vec!["a note".to_owned()],
    };

    let stop = github(root.path(), Some(GITHUB), Some(&gh), &mut planted);
    assert!(matches!(stop, Some(GithubStop::Unapplied(_))), "{stop:?}");
    // What was planted before the refusal stays planted.
    assert!(layout::codeowners(root.path()).is_file());

    let (code, stdout, stderr) = reported(&planted, stop.as_ref());
    assert_eq!(code, FAILED);
    assert_eq!(stdout, "AGENTS.md\n.github/CODEOWNERS\n");
    assert_eq!(
        stderr,
        "a note\n\
         gh api -X POST repos/example-owner/example-repo/rulesets could not be applied:\n\
         gh: Resource not accessible by integration (HTTP 403)\n\
         {\"message\":\"Resource not accessible by integration\",\"status\":\"403\"}\n"
    );
}

#[test]
fn a_default_branch_reporting_the_old_job_name_is_refused_after_codeowners_and_answers_failed() {
    let root = tempfile::tempdir().expect("a temp root");
    let gh = on_master(&before_the_rename()).answer("GET", LIST, "[]");
    let mut planted = Planted::default();

    let stop = github(root.path(), Some(GITHUB), Some(&gh), &mut planted);
    assert!(
        matches!(stop, Some(GithubStop::Unapplied(Unapplied::Ungated { .. }))),
        "{stop:?}"
    );
    assert!(gh.writes().is_empty(), "{:?}", gh.calls());
    // The region written before the refusal stays written, and is named.
    assert!(layout::codeowners(root.path()).is_file());

    let (code, stdout, stderr) = reported(&planted, stop.as_ref());
    assert_eq!(code, FAILED);
    assert_eq!(stdout, ".github/CODEOWNERS\n");
    assert_eq!(
        stderr,
        "master's .github/workflows/plotplot-check.yml names no job \"garden\" \
         (jobs: check, reported as \"plotplot check --strict\"); land the workflow on master \
         first, then run plotplot init --github again\n"
    );
}

const POLICIES: &str = "repos/example-owner/example-repo/actions/policies";

/// A public repository whose default branch holds the gate and which has no policy.
fn public_with_no_policy() -> Recorded {
    on_master(&workflow(true))
        .answer(
            "GET",
            REPOSITORY,
            r#"{"default_branch":"master","private":false}"#,
        )
        .answer(
            "GET",
            &format!("{POLICIES}?per_page=100"),
            r#"{"total_count":0,"policies":[]}"#,
        )
        .answer("GET", LIST, "[]")
        .answer("POST", LIST, r#"{"id":41}"#)
}

#[test]
fn a_public_repository_gets_the_policy_before_the_ruleset_that_needs_it() {
    let root = tempfile::tempdir().expect("a temp root");
    let gh = public_with_no_policy().answer("POST", POLICIES, r#"{"id":7}"#);
    let mut planted = Planted::default();

    let stop = github(root.path(), Some(GITHUB), Some(&gh), &mut planted);
    assert!(stop.is_none(), "{stop:?}");
    let written: Vec<String> = gh.writes().into_iter().map(|(_, path, _)| path).collect();
    assert_eq!(written, [POLICIES, LIST]);
    assert!(
        planted.changed[1].starts_with("Actions policy "),
        "{:?}",
        planted.changed
    );
}

#[test]
fn a_policy_github_refuses_leaves_the_ruleset_off_and_says_so() {
    let root = tempfile::tempdir().expect("a temp root");
    let gh = public_with_no_policy().ran(
        "POST",
        POLICIES,
        Ran {
            code: 1,
            stdout: String::new(),
            stderr: "gh: Must have admin rights to Repository. (HTTP 403)\n".to_owned(),
        },
    );
    let mut planted = Planted::default();

    let stop = github(root.path(), Some(GITHUB), Some(&gh), &mut planted);
    assert_eq!(gh.writes().len(), 1, "the ruleset is not asked for");
    let (code, _, stderr) = reported(&planted, stop.as_ref());
    assert_eq!(code, FAILED);
    assert!(stderr.contains("HTTP 403"), "{stderr}");
    assert!(
        stderr.contains("\"plotplot: the default branch\" was not applied"),
        "{stderr}"
    );
}

#[test]
fn a_default_branch_with_no_workflow_is_refused_naming_the_missing_file() {
    let root = tempfile::tempdir().expect("a temp root");
    let gh = Recorded::default()
        .answer("GET", REPOSITORY, r#"{"default_branch":"master"}"#)
        .ran(
            "RAW",
            ON_MASTER,
            Ran {
                code: 1,
                stdout: r#"{"message":"Not Found","status":"404"}"#.to_owned(),
                stderr: "gh: Not Found (HTTP 404)\n".to_owned(),
            },
        )
        .answer("GET", LIST, "[]");
    let mut planted = Planted::default();

    let stop = github(root.path(), Some(GITHUB), Some(&gh), &mut planted);
    assert!(gh.writes().is_empty(), "{:?}", gh.calls());
    let (code, _, stderr) = reported(&planted, stop.as_ref());
    assert_eq!(code, FAILED);
    assert_eq!(
        stderr,
        "master has no .github/workflows/plotplot-check.yml; land the workflow on master \
         first, then run plotplot init --github again\n"
    );
}

#[test]
fn a_gate_that_cannot_be_read_prints_ghs_own_words_and_touches_no_ruleset() {
    let root = tempfile::tempdir().expect("a temp root");
    let gh = Recorded::default()
        .answer("GET", REPOSITORY, r#"{"default_branch":"master"}"#)
        .ran(
            "RAW",
            ON_MASTER,
            Ran {
                code: 1,
                stdout: String::new(),
                stderr: "gh: Bad credentials (HTTP 401)\n".to_owned(),
            },
        );
    let mut planted = Planted::default();

    let stop = github(root.path(), Some(GITHUB), Some(&gh), &mut planted);
    assert_eq!(gh.calls().len(), 2, "{:?}", gh.calls());
    let (code, _, stderr) = reported(&planted, stop.as_ref());
    assert_eq!(code, FAILED);
    assert_eq!(
        stderr,
        format!(
            "{} could not be applied:\ngh: Bad credentials (HTTP 401)\n",
            crate::platform::gh::raw_line(ON_MASTER)
        )
    );
}

#[test]
fn without_gh_github_refuses_with_usage_and_writes_nothing_of_its_own() {
    let root = tempfile::tempdir().expect("a temp root");
    let mut planted = Planted {
        changed: vec!["garden.lock".to_owned()],
        notes: Vec::new(),
    };
    let stop = github(root.path(), Some(GITHUB), None, &mut planted);
    assert!(
        matches!(stop, Some(GithubStop::Unreachable(Unreachable::NoGh))),
        "{stop:?}"
    );
    assert!(!layout::codeowners(root.path()).exists());

    let (code, stdout, stderr) = reported(&planted, stop.as_ref());
    assert_eq!(code, USAGE);
    assert_eq!(
        stdout, "garden.lock\n",
        "the plain planting is still reported"
    );
    assert_eq!(stderr.lines().count(), 1, "{stderr}");
    assert!(stderr.contains("gh is not on PATH"), "{stderr}");
}

#[test]
fn an_origin_off_github_refuses_with_usage_and_asks_gh_nothing() {
    let root = tempfile::tempdir().expect("a temp root");
    let gh = Recorded::default();
    let mut planted = Planted::default();
    let stop = github(
        root.path(),
        Some("https://example.invalid/jahala/fixture.git"),
        Some(&gh),
        &mut planted,
    );
    assert!(
        matches!(
            stop,
            Some(GithubStop::Unreachable(Unreachable::NotGithub { .. }))
        ),
        "{stop:?}"
    );
    assert!(gh.calls().is_empty(), "{:?}", gh.calls());
    assert!(!layout::codeowners(root.path()).exists());

    let (code, stdout, stderr) = reported(&planted, stop.as_ref());
    assert_eq!(code, USAGE);
    assert!(stdout.is_empty(), "{stdout}");
    assert_eq!(stderr.lines().count(), 1, "{stderr}");
    assert!(stderr.contains("example.invalid"), "{stderr}");
    assert!(stderr.contains("github.com"), "{stderr}");
}

#[test]
fn a_codeowners_with_broken_markers_is_refused_before_any_call() {
    let root = tempfile::tempdir().expect("a temp root");
    let path = layout::codeowners(root.path());
    std::fs::create_dir_all(path.parent().expect("a parent")).expect("the directory");
    std::fs::write(&path, "# plotplot:begin\n* @someone\n").expect("a broken region");
    let gh = Recorded::default();
    let mut planted = Planted::default();

    let stop = github(root.path(), Some(GITHUB), Some(&gh), &mut planted);
    assert!(
        matches!(stop, Some(GithubStop::Failed(Error::Codeowners { .. }))),
        "{stop:?}"
    );
    assert!(gh.calls().is_empty(), "{:?}", gh.calls());
    assert_eq!(
        std::fs::read_to_string(&path).expect("the file"),
        "# plotplot:begin\n* @someone\n"
    );
    let (code, _, stderr) = reported(&planted, stop.as_ref());
    assert_eq!(code, FAILED);
    assert!(stderr.starts_with(layout::CODEOWNERS), "{stderr}");
}
