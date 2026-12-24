//! The tests of `platform` and its modules.

use super::codeowners::*;
use super::gate::*;
use super::gh::recorded::Recorded;
use super::gh::*;
use super::readback::*;
use super::ruleset::*;
use super::*;
use serde_json::{Value, json};

use crate::error::Error;
use crate::process::Ran;
use crate::table::LiveFinding;
use crate::table::Verdict;

fn repo() -> Repository {
    Repository {
        owner: "example-owner".to_owned(),
        name: "example-repo".to_owned(),
    }
}

/// The gate as the stem writes it, on the default branch: one job reporting `garden`.
fn gated() -> Gate {
    Gate {
        branch: "main".to_owned(),
        jobs: Some(gate_jobs(&crate::init::gate::workflow(false))),
    }
}

const LIST: &str = "repos/example-owner/example-repo/rulesets";
const ONE: &str = "repos/example-owner/example-repo/rulesets/41";

// ------------------------------------------------------------------ the ruleset

#[test]
fn the_desired_body_is_byte_stable_json_with_three_rules_in_order() {
    let body = ruleset_body();
    assert_eq!(
        body,
        concat!(
            r#"{"bypass_actors":[],"#,
            r#""conditions":{"ref_name":{"exclude":[],"include":["~DEFAULT_BRANCH"]}},"#,
            r#""enforcement":"active","#,
            r#""name":"plotplot: the default branch","#,
            r#""rules":[{"type":"deletion"},{"type":"non_fast_forward"},"#,
            r#"{"parameters":{"required_status_checks":[{"context":"garden"}],"#,
            r#""strict_required_status_checks_policy":false},"type":"required_status_checks"}],"#,
            r#""target":"branch"}"#,
        )
    );
    assert_eq!(body, ruleset_body(), "the same bytes every time");
    assert!(!body.contains("required_linear_history"), "{body}");
    assert!(!body.contains("linear"), "{body}");
}

#[test]
fn the_required_check_is_the_one_constant_the_body_names() {
    let desired = desired_ruleset();
    assert_eq!(
        desired["rules"][2]["parameters"]["required_status_checks"][0]["context"],
        REQUIRED_CHECK
    );
    assert_eq!(REQUIRED_CHECK, "garden");
}

#[test]
fn a_ruleset_github_handed_back_with_its_own_fields_is_the_same_ruleset() {
    // What GitHub answers for a ruleset it holds: its own ids, links and defaults added,
    // the lists and keys in its own order.
    let held: Value = serde_json::from_str(
        r#"{"id":41,"name":"plotplot: the default branch","target":"branch",
                "source_type":"Repository","source":"example-owner/example-repo",
                "enforcement":"active","bypass_actors":[],
                "conditions":{"ref_name":{"exclude":[],"include":["~DEFAULT_BRANCH"]}},
                "rules":[
                  {"type":"non_fast_forward"},
                  {"type":"required_status_checks","parameters":{
                     "strict_required_status_checks_policy":false,
                     "do_not_enforce_on_create":false,
                     "required_status_checks":[{"context":"garden","integration_id":15368}]}},
                  {"type":"deletion"}],
                "node_id":"RRS_x","current_user_can_bypass":"never"}"#,
    )
    .expect("a ruleset as GitHub shapes one");
    assert!(same_ruleset(&held));
}

#[test]
fn a_ruleset_that_says_something_else_is_a_different_ruleset() {
    let desired = desired_ruleset();
    let mut changes: Vec<(&str, Value)> = Vec::new();

    let mut evaluate = desired.clone();
    evaluate["enforcement"] = Value::from("evaluate");
    changes.push(("enforcement", evaluate));

    let mut linear = desired.clone();
    if let Some(rules) = linear["rules"].as_array_mut() {
        rules.push(json!({"type": "required_linear_history"}));
    }
    changes.push(("a rule added", linear));

    let mut fewer = desired.clone();
    if let Some(rules) = fewer["rules"].as_array_mut() {
        rules.remove(0);
    }
    changes.push(("a rule taken away", fewer));

    let mut renamed = desired.clone();
    renamed["rules"][2]["parameters"]["required_status_checks"][0]["context"] =
        Value::from("plotplot check --strict");
    changes.push(("another context", renamed));

    let mut strict = desired.clone();
    strict["rules"][2]["parameters"]["strict_required_status_checks_policy"] = Value::from(true);
    changes.push(("strict", strict));

    let mut every = desired.clone();
    every["conditions"]["ref_name"]["include"] = json!(["~ALL"]);
    changes.push(("every branch", every));

    let mut tag = desired.clone();
    tag["target"] = Value::from("tag");
    changes.push(("target", tag));

    let mut bare = desired.clone();
    if let Some(object) = bare.as_object_mut() {
        object.remove("conditions");
    }
    changes.push(("no conditions", bare));

    for (what, held) in changes {
        assert!(!same_ruleset(&held), "{what}: {held}");
    }
    assert!(same_ruleset(&desired));
}

#[test]
fn an_absent_ruleset_is_posted_with_the_desired_body() {
    let gh = Recorded::default().answer(
        "GET",
        LIST,
        r#"[{"id":7,"name":"somebody else's","target":"branch"}]"#,
    );
    let gh = gh.answer("POST", LIST, r#"{"id":41}"#);

    let applied = apply_ruleset(&gh, &repo(), &gated()).expect("applied");
    assert_eq!(
        applied.as_deref(),
        Some("ruleset \"plotplot: the default branch\" applied on example-owner/example-repo")
    );
    assert_eq!(
        gh.calls(),
        [
            ("GET".to_owned(), LIST.to_owned(), None),
            ("POST".to_owned(), LIST.to_owned(), Some(ruleset_body())),
        ]
    );
}

#[test]
fn a_present_and_equal_ruleset_makes_no_writing_call() {
    let gh = Recorded::default()
        .answer(
            "GET",
            LIST,
            r#"[{"id":41,"name":"plotplot: the default branch"}]"#,
        )
        .answer("GET", ONE, &ruleset_body());

    assert_eq!(apply_ruleset(&gh, &repo(), &gated()).expect("read"), None);
    assert!(gh.writes().is_empty(), "{:?}", gh.calls());
    assert_eq!(gh.calls().len(), 2, "{:?}", gh.calls());
}

#[test]
fn a_present_and_different_ruleset_is_put_to_its_id() {
    let mut held = desired_ruleset();
    held["enforcement"] = Value::from("disabled");
    let gh = Recorded::default()
        .answer(
            "GET",
            LIST,
            r#"[{"id":41,"name":"plotplot: the default branch"}]"#,
        )
        .answer("GET", ONE, &held.to_string())
        .answer("PUT", ONE, r#"{"id":41}"#);

    let applied = apply_ruleset(&gh, &repo(), &gated()).expect("applied");
    assert!(applied.is_some());
    assert_eq!(
        gh.writes(),
        [("PUT".to_owned(), ONE.to_owned(), Some(ruleset_body()))]
    );
}

#[test]
fn a_refused_write_carries_ghs_own_words_and_the_call() {
    let refusal = Ran {
        code: 1,
        stdout: r#"{"message":"Validation Failed","status":"422"}"#.to_owned(),
        stderr: "gh: Validation Failed (HTTP 422)\n".to_owned(),
    };
    let gh = Recorded::default()
        .answer("GET", LIST, "[]")
        .ran("POST", LIST, refusal.clone());

    let unapplied = apply_ruleset(&gh, &repo(), &gated()).expect_err("gh refused");
    assert_eq!(
        unapplied,
        Unapplied::Refused {
            call: "gh api -X POST repos/example-owner/example-repo/rulesets".to_owned(),
            ran: refusal,
        }
    );
    assert_eq!(
        unapplied_text(&unapplied),
        "gh api -X POST repos/example-owner/example-repo/rulesets could not be applied:\n\
             gh: Validation Failed (HTTP 422)\n\
             {\"message\":\"Validation Failed\",\"status\":\"422\"}\n"
    );
}

#[test]
fn a_list_that_is_not_a_list_is_unreadable_and_nothing_is_written() {
    let gh = Recorded::default().answer("GET", LIST, r#"{"message":"Moved"}"#);
    let unapplied = apply_ruleset(&gh, &repo(), &gated()).expect_err("not a list");
    assert!(
        matches!(&unapplied, Unapplied::Unreadable { call, .. } if call == "gh api repos/example-owner/example-repo/rulesets"),
        "{unapplied:?}"
    );
    assert!(gh.writes().is_empty());
    assert!(unapplied_text(&unapplied).contains(r#"{"message":"Moved"}"#));
}

#[test]
fn gh_is_called_as_a_planter_would_type_it() {
    assert_eq!(call_args("GET", "repos/o/r", false), ["api", "repos/o/r"]);
    assert_eq!(
        call_args("POST", "repos/o/r/rulesets", true),
        ["api", "-X", "POST", "repos/o/r/rulesets", "--input", "-"]
    );
    assert_eq!(call_line("GET", "repos/o/r"), "gh api repos/o/r");
    assert_eq!(
        call_line("PUT", "repos/o/r/rulesets/41"),
        "gh api -X PUT repos/o/r/rulesets/41"
    );
}

// ------------------------------------------------------------------ the origin

#[test]
fn the_owner_is_read_from_https_and_ssh_origins_with_and_without_git() {
    for origin in [
        "https://github.com/example-owner/example-repo.git",
        "https://github.com/example-owner/example-repo",
        "https://github.com/example-owner/example-repo/",
        "git@github.com:example-owner/example-repo.git",
        "git@github.com:example-owner/example-repo",
        "ssh://git@github.com/example-owner/example-repo.git",
    ] {
        assert_eq!(github_repository(origin), Some(repo()), "{origin}");
    }
    assert_eq!(repo().slug(), "example-owner/example-repo");
}

#[test]
fn an_origin_off_github_or_out_of_shape_names_no_repository() {
    for origin in [
        "https://example.invalid/jahala/fixture.git",
        "https://gitlab.com/example-owner/example-repo.git",
        "git@gitlab.com:example-owner/example-repo.git",
        "https://github.com/example-owner",
        "https://github.com/example-owner/example-repo/tree/main",
        "https://github.com/example-owner/../x",
        "https://github.com/example owner/example-repo",
        "https://github.com/example-owner/example-repo?x=1",
        "/work/a/local/clone",
        "",
    ] {
        assert_eq!(github_repository(origin), None, "{origin}");
    }
}

#[test]
fn reach_asks_for_gh_first_and_then_for_a_github_origin() {
    let github = Some("https://github.com/example-owner/example-repo.git");
    assert_eq!(reach(None::<()>, github), Err(Unreachable::NoGh));
    assert_eq!(reach(None::<()>, None), Err(Unreachable::NoGh));
    assert_eq!(reach(Some(()), None), Err(Unreachable::NoOrigin));
    assert_eq!(
        reach(Some(()), Some("https://example.invalid/o/r.git")),
        Err(Unreachable::NotGithub {
            origin: "https://example.invalid/o/r.git".to_owned()
        })
    );
    assert_eq!(reach(Some(()), github), Ok(((), repo())));

    for why in [
        Unreachable::NoGh,
        Unreachable::NoOrigin,
        Unreachable::NotGithub {
            origin: "https://example.invalid/o/r.git".to_owned(),
        },
    ] {
        let line = why.to_string();
        assert!(!line.contains('\n'), "{line}");
        assert!(!line.contains("  "), "{line}");
    }
    assert!(Unreachable::NoGh.to_string().contains("gh"));
    assert!(
        Unreachable::NotGithub {
            origin: "https://example.invalid/o/r.git".to_owned()
        }
        .to_string()
        .contains("github.com")
    );
}

// ------------------------------------------------------------------ CODEOWNERS

#[test]
fn the_region_names_the_owner_for_the_twelve_guarded_paths_in_order() {
    let region = codeowners_region("example-owner");
    let lines: Vec<&str> = region.lines().collect();
    assert_eq!(
        lines,
        [
            "# plotplot:begin",
            "/.githooks/ @example-owner",
            "/garden.lock @example-owner",
            "/garden.json @example-owner",
            "/AGENTS.md @example-owner",
            "/CLAUDE.md @example-owner",
            "/weeder.toml @example-owner",
            "/.claude/settings.json @example-owner",
            "/.gemini/settings.json @example-owner",
            "/.codex/hooks.json @example-owner",
            "/.github/workflows/plotplot-check.yml @example-owner",
            "/.github/CODEOWNERS @example-owner",
            "/docs/tend/ @example-owner",
            "# plotplot:end",
        ]
    );
    assert!(!region.ends_with('\n'), "the markers bound the region");
}

#[test]
fn each_guarded_path_is_the_one_its_own_module_spells() {
    use crate::{install, layout};
    assert_eq!(GUARDED[0], format!("/{}/", layout::GITHOOKS_DIR));
    assert_eq!(GUARDED[1], format!("/{}", layout::GARDEN_LOCK));
    assert_eq!(GUARDED[2], format!("/{}", layout::GARDEN_JSON));
    assert_eq!(GUARDED[3], format!("/{}", layout::AGENTS_MD));
    assert_eq!(GUARDED[6], format!("/{}", install::CLAUDE_SETTINGS));
    assert_eq!(GUARDED[7], format!("/{}", install::GEMINI_SETTINGS));
    assert_eq!(GUARDED[8], format!("/{}", install::CODEX_HOOKS));
    assert_eq!(GUARDED[9], format!("/{}", layout::WORKFLOW));
    assert_eq!(GUARDED[10], format!("/{}", layout::CODEOWNERS));
}

#[test]
fn a_file_with_no_region_gets_it_after_one_blank_line() {
    let region = codeowners_region("o");
    assert_eq!(
        codeowners_in("* @someone\n", &region).expect("planted"),
        format!("* @someone\n\n{region}\n")
    );
    assert_eq!(
        codeowners_in("", &region).expect("planted"),
        format!("{region}\n")
    );
}

#[test]
fn the_region_is_idempotent_and_foreign_lines_stay_byte_for_byte() {
    let above = "# Owners this repository keeps for itself.\n\n";
    let below = "\n*.md @someone\n";
    let old = "# plotplot:begin\n/garden.lock @previous-owner\n# plotplot:end";
    let start = format!("{above}{old}{below}");

    let region = codeowners_region("example-owner");
    let once = codeowners_in(&start, &region).expect("the first planting");
    assert_eq!(once, format!("{above}{region}{below}"));
    let twice = codeowners_in(&once, &region).expect("the second planting");
    assert_eq!(once, twice);
}

#[test]
fn markers_that_do_not_make_one_region_are_refused_naming_the_file() {
    let region = codeowners_region("o");
    for broken in [
        format!("{BEGIN}\n/x @o\n"),
        format!("/x @o\n{END}\n"),
        format!("{END}\n{BEGIN}\n"),
        format!("{BEGIN}\n{END}\n{BEGIN}\n{END}\n"),
    ] {
        match codeowners_in(&broken, &region) {
            Err(Error::Codeowners { problem }) => {
                assert!(problem.starts_with(crate::layout::CODEOWNERS), "{problem}");
                assert!(!problem.contains('\n'), "{problem}");
            }
            other => panic!("{broken:?} was not refused: {other:?}"),
        }
    }
}

// ------------------------------------------------------------------ the read-back

const REPOSITORY: &str = "repos/example-owner/example-repo";
const RULES: &str = "repos/example-owner/example-repo/rules/branches/main";

/// The rules GitHub reports in force on a branch the desired ruleset protects, as its
/// `rules/branches` endpoint shapes them.
const IN_FORCE: &str = r#"[
        {"type":"deletion","ruleset_source_type":"Repository","ruleset_source":"example-owner/example-repo","ruleset_id":41},
        {"type":"non_fast_forward","ruleset_source_type":"Repository","ruleset_source":"example-owner/example-repo","ruleset_id":41},
        {"type":"required_status_checks","parameters":{"required_status_checks":[{"context":"garden"}],"strict_required_status_checks_policy":false},"ruleset_source_type":"Repository","ruleset_source":"example-owner/example-repo","ruleset_id":41}
    ]"#;

fn verdicts(findings: &[LiveFinding]) -> Vec<(&str, Verdict)> {
    findings
        .iter()
        .map(|finding| (finding.check, finding.verdict))
        .collect()
}

fn rules(json: &str) -> Value {
    serde_json::from_str(json).expect("rules as GitHub shapes them")
}

#[test]
fn the_rules_in_force_read_back_as_three_ok_lines_naming_branch_and_ruleset() {
    let findings = read_back("main", &rules(IN_FORCE));
    assert_eq!(
        verdicts(&findings),
        [
            ("required check", Verdict::Ok),
            ("force push", Verdict::Ok),
            ("deletion", Verdict::Ok),
        ]
    );
    for finding in &findings {
        assert!(finding.detail.contains("main"), "{finding:?}");
        assert!(finding.detail.contains("ruleset 41"), "{finding:?}");
        assert!(!finding.detail.contains("  "), "{finding:?}");
    }
    assert!(findings[0].detail.contains("garden"), "{findings:?}");
}

#[test]
fn no_rules_in_force_fails_all_three_and_says_what_is_required_instead() {
    let findings = read_back("main", &rules("[]"));
    assert_eq!(
        verdicts(&findings),
        [
            ("required check", Verdict::Fail),
            ("force push", Verdict::Fail),
            ("deletion", Verdict::Fail),
        ]
    );
    assert!(findings[0].detail.contains("none"), "{findings:?}");
}

#[test]
fn another_required_context_fails_the_required_check_and_names_it() {
    let other = IN_FORCE.replace(
        r#"{"context":"garden"}"#,
        r#"{"context":"ci"},{"context":"lint"}"#,
    );
    let findings = read_back("main", &rules(&other));
    assert_eq!(findings[0].verdict, Verdict::Fail, "{findings:?}");
    assert!(findings[0].detail.contains("ci, lint"), "{findings:?}");
    assert_eq!(findings[1].verdict, Verdict::Ok);
    assert_eq!(findings[2].verdict, Verdict::Ok);
}

#[test]
fn a_missing_force_push_rule_fails_that_line_alone() {
    let mut held = rules(IN_FORCE);
    if let Some(list) = held.as_array_mut() {
        list.retain(|rule| rule["type"] != "non_fast_forward");
    }
    let findings = read_back("main", &held);
    assert_eq!(
        verdicts(&findings),
        [
            ("required check", Verdict::Ok),
            ("force push", Verdict::Fail),
            ("deletion", Verdict::Ok),
        ]
    );
}

#[test]
fn a_missing_deletion_rule_fails_that_line_alone() {
    let mut held = rules(IN_FORCE);
    if let Some(list) = held.as_array_mut() {
        list.retain(|rule| rule["type"] != "deletion");
    }
    let findings = read_back("main", &held);
    assert_eq!(
        verdicts(&findings),
        [
            ("required check", Verdict::Ok),
            ("force push", Verdict::Ok),
            ("deletion", Verdict::Fail),
        ]
    );
}

#[test]
fn the_read_back_asks_three_read_only_questions_and_no_more() {
    let gh = Recorded::default()
        .answer(
            "GET",
            REPOSITORY,
            r#"{"default_branch":"main","name":"example-repo"}"#,
        )
        .answer("GET", RULES, IN_FORCE)
        .raw_answer(WORKFLOW_ON_MAIN, &crate::init::gate::workflow(false));
    let findings = read(&gh, &repo());
    assert_eq!(findings.len(), READ_BACK.len(), "{findings:?}");
    assert!(
        findings
            .iter()
            .all(|finding| finding.verdict == Verdict::Ok),
        "{findings:?}"
    );
    assert_eq!(
        gh.calls(),
        [
            ("GET".to_owned(), REPOSITORY.to_owned(), None),
            ("GET".to_owned(), RULES.to_owned(), None),
            ("RAW".to_owned(), WORKFLOW_ON_MAIN.to_owned(), None),
        ]
    );
}

#[test]
fn a_failing_call_is_one_unavailable_line_carrying_ghs_first_line() {
    let gh = Recorded::default().ran(
        "GET",
        REPOSITORY,
        Ran {
            code: 1,
            stdout: r#"{"message":"Not Found"}"#.to_owned(),
            stderr: "gh: Not Found (HTTP 404)\n".to_owned(),
        },
    );
    let findings = read(&gh, &repo());
    assert_eq!(verdicts(&findings), [("platform", Verdict::Unavailable)]);
    assert_eq!(findings[0].detail, "gh: Not Found (HTTP 404)");
}

#[test]
fn an_answer_with_no_default_branch_is_unavailable_and_asks_nothing_more() {
    let gh = Recorded::default().answer("GET", REPOSITORY, r#"{"name":"example-repo"}"#);
    let findings = read(&gh, &repo());
    assert_eq!(verdicts(&findings), [("platform", Verdict::Unavailable)]);
    assert!(
        findings[0].detail.contains("default_branch"),
        "{findings:?}"
    );
    assert_eq!(gh.calls().len(), 1);
}

#[test]
fn a_branch_name_is_escaped_where_a_path_would_read_it_otherwise() {
    assert_eq!(branch_segment("main"), "main");
    assert_eq!(branch_segment("release/2026"), "release/2026");
    assert_eq!(branch_segment("a#b%c"), "a%23b%25c");
}

// ------------------------------------------------------------------ the gate

/// The stem's own workflow with its job named as master's was before the rename.
fn renamed(workflow: &str) -> String {
    let text = workflow.replace("    name: garden\n", "    name: plotplot check --strict\n");
    assert_ne!(text, workflow, "the name line was there to change");
    text
}

fn job(key: &str, name: &str) -> Job {
    Job {
        key: key.to_owned(),
        name: name.to_owned(),
    }
}

#[test]
fn the_workflow_init_writes_declares_one_job_garden_reporting_garden() {
    for own in [true, false] {
        let jobs = gate_jobs(&crate::init::gate::workflow(own));
        assert_eq!(jobs, [job("garden", "garden")]);
        assert!(reports(&jobs, REQUIRED_CHECK));
    }
}

#[test]
fn a_job_whose_name_line_says_something_else_reports_that() {
    let jobs = gate_jobs(&renamed(&crate::init::gate::workflow(true)));
    assert_eq!(jobs, [job("garden", "plotplot check --strict")]);
    assert!(!reports(&jobs, REQUIRED_CHECK));
    assert!(reports(&jobs, "plotplot check --strict"));
}

#[test]
fn a_job_with_no_name_line_reports_its_key() {
    let workflow = "\
name: ci
on: push

jobs:
  lint:
    runs-on: ubuntu-latest
    steps:
      - name: run the linter
        run: make lint
  garden:
    runs-on: ubuntu-latest
    name: plotplot check --strict
";
    assert_eq!(
        gate_jobs(workflow),
        [
            job("lint", "lint"),
            job("garden", "plotplot check --strict")
        ]
    );
}

#[test]
fn a_file_with_no_jobs_section_declares_no_job() {
    for workflow in [
        "",
        "name: ci\non: push\n",
        // Indented, `jobs:` is some other mapping's key.
        "name: ci\nenv:\n  jobs:\n  garden:\n    name: garden\n",
        // `jobs:` with anything after it on the line is not the line this reads.
        "jobs: {garden: {name: garden}}\n",
    ] {
        assert_eq!(gate_jobs(workflow), [], "{workflow:?}");
    }
}

#[test]
fn quotes_around_a_name_are_removed() {
    let workflow = "jobs:\n  one:\n    name: \"garden\"\n  two:\n    name: 'plotplot check --strict'\n  three:\n    name:   spaced out  \n";
    assert_eq!(
        gate_jobs(workflow),
        [
            job("one", "garden"),
            job("two", "plotplot check --strict"),
            job("three", "spaced out"),
        ]
    );
}

#[test]
fn a_steps_name_line_is_never_a_job_or_a_jobs_name() {
    let workflow = "\
jobs:
  check:
    runs-on: ubuntu-latest
    steps:
      - name: garden
        run: plotplot check --strict
      - name: plotplot check --strict
";
    let jobs = gate_jobs(workflow);
    assert_eq!(jobs, [job("check", "check")]);
    assert!(!reports(&jobs, REQUIRED_CHECK));
}

#[test]
fn a_top_level_line_ends_the_jobs_section_and_comments_do_not() {
    let workflow = "\
jobs:
  # A comment at the jobs' own indent.
# A comment at the top.

  garden:
    name: garden
env:
  other:
    name: not a job
";
    assert_eq!(gate_jobs(workflow), [job("garden", "garden")]);
}

#[test]
fn a_key_that_is_not_a_job_id_starts_no_job() {
    let workflow = "jobs:\n  a job:\n    name: garden\n  garden: # trailing\n    name: garden\n";
    assert_eq!(gate_jobs(workflow), []);
}

const WORKFLOW_ON_MAIN: &str =
    "repos/example-owner/example-repo/contents/.github/workflows/plotplot-check.yml?ref=main";
const ABOUT: &str = r#"{"default_branch":"main","name":"example-repo"}"#;

fn not_found() -> Ran {
    Ran {
        code: 1,
        stdout: r#"{"message":"Not Found","status":"404"}"#.to_owned(),
        stderr: "gh: Not Found (HTTP 404)\n".to_owned(),
    }
}

#[test]
fn the_file_is_read_raw_as_a_planter_would_type_it() {
    assert_eq!(
        raw_args("repos/o/r/contents/x.yml?ref=main"),
        [
            "api",
            "-H",
            "Accept: application/vnd.github.raw+json",
            "repos/o/r/contents/x.yml?ref=main"
        ]
    );
    assert_eq!(
        raw_line("repos/o/r/contents/x.yml?ref=main"),
        "gh api -H \"Accept: application/vnd.github.raw+json\" repos/o/r/contents/x.yml?ref=main"
    );
    assert_eq!(workflow_path(&repo(), "main"), WORKFLOW_ON_MAIN);
}

#[test]
fn a_branch_in_the_query_is_escaped_where_a_query_would_read_it_otherwise() {
    assert_eq!(branch_query("main"), "main");
    assert_eq!(branch_query("release/2026"), "release/2026");
    assert_eq!(branch_query("a#b%c&d+e"), "a%23b%25c%26d%2Be");
}

/// The gate on the default branch, asked for as `init --github` and `doctor` ask.
fn default_gate(gh: &Recorded) -> std::result::Result<Gate, Unapplied> {
    let about = about(gh, &repo())?;
    read_gate(gh, &repo(), &about.default_branch)
}

#[test]
fn the_gate_is_read_from_the_default_branch_with_two_read_only_calls() {
    let gh = Recorded::default()
        .answer("GET", REPOSITORY, ABOUT)
        .raw_answer(WORKFLOW_ON_MAIN, &crate::init::gate::workflow(false));
    let gate = default_gate(&gh).expect("read");
    assert_eq!(
        gate,
        Gate {
            branch: "main".to_owned(),
            jobs: Some(vec![job("garden", "garden")]),
        }
    );
    assert!(gate.reports(REQUIRED_CHECK));
    assert_eq!(
        gh.calls(),
        [
            ("GET".to_owned(), REPOSITORY.to_owned(), None),
            ("RAW".to_owned(), WORKFLOW_ON_MAIN.to_owned(), None),
        ]
    );
}

#[test]
fn a_404_or_an_empty_answer_is_a_branch_with_no_workflow() {
    for ran in [
        not_found(),
        Ran::default(),
        Ran {
            code: 0,
            stdout: "\n".to_owned(),
            stderr: String::new(),
        },
    ] {
        let gh = Recorded::default().answer("GET", REPOSITORY, ABOUT).ran(
            "RAW",
            WORKFLOW_ON_MAIN,
            ran.clone(),
        );
        let gate = default_gate(&gh).expect("read");
        assert_eq!(gate.jobs, None, "{ran:?}");
        assert!(!gate.reports(REQUIRED_CHECK));
    }
}

#[test]
fn a_failed_read_of_the_file_that_is_not_a_404_is_refused_with_ghs_words() {
    let forbidden = Ran {
        code: 1,
        stdout: String::new(),
        stderr: "gh: Resource not accessible by integration (HTTP 403)\n".to_owned(),
    };
    let gh = Recorded::default().answer("GET", REPOSITORY, ABOUT).ran(
        "RAW",
        WORKFLOW_ON_MAIN,
        forbidden.clone(),
    );
    assert_eq!(
        default_gate(&gh),
        Err(Unapplied::Refused {
            call: raw_line(WORKFLOW_ON_MAIN),
            ran: forbidden,
        })
    );
}

#[test]
fn a_repository_answer_with_no_default_branch_is_unreadable_and_reads_no_file() {
    let gh = Recorded::default().answer("GET", REPOSITORY, r#"{"name":"example-repo"}"#);
    let unread = default_gate(&gh).expect_err("no branch");
    assert!(
        matches!(&unread, Unapplied::Unreadable { problem, .. } if problem.contains("default_branch")),
        "{unread:?}"
    );
    assert_eq!(gh.calls().len(), 1, "{:?}", gh.calls());
}

fn gate_with(jobs: Option<Vec<Job>>) -> Gate {
    Gate {
        branch: "master".to_owned(),
        jobs,
    }
}

#[test]
fn a_gate_reporting_the_old_name_is_refused_before_any_ruleset_is_written() {
    let gh = Recorded::default().answer("GET", LIST, "[]");
    let gate = gate_with(Some(vec![job("check", "plotplot check --strict")]));

    let unapplied = apply_ruleset(&gh, &repo(), &gate).expect_err("refused");
    assert!(gh.writes().is_empty(), "{:?}", gh.calls());
    assert_eq!(
        unapplied_text(&unapplied),
        "master's .github/workflows/plotplot-check.yml names no job \"garden\" \
             (jobs: check, reported as \"plotplot check --strict\"); land the workflow on master \
             first, then run plotplot init --github again\n"
    );
}

#[test]
fn a_branch_with_no_workflow_is_refused_naming_the_missing_file() {
    let gh = Recorded::default().answer("GET", LIST, "[]");
    let unapplied = apply_ruleset(&gh, &repo(), &gate_with(None)).expect_err("refused");
    assert!(gh.writes().is_empty(), "{:?}", gh.calls());
    assert_eq!(
        unapplied_text(&unapplied),
        "master has no .github/workflows/plotplot-check.yml; land the workflow on master \
             first, then run plotplot init --github again\n"
    );
}

#[test]
fn a_workflow_with_no_jobs_is_refused_saying_it_found_none() {
    let gh = Recorded::default().answer("GET", LIST, "[]");
    let unapplied = apply_ruleset(&gh, &repo(), &gate_with(Some(Vec::new()))).expect_err("refused");
    assert!(
        unapplied_text(&unapplied).starts_with(
            "master's .github/workflows/plotplot-check.yml names no job \"garden\" (jobs: none); "
        ),
        "{}",
        unapplied_text(&unapplied)
    );
}

#[test]
fn a_ruleset_already_requiring_the_check_adds_the_deadlock_line() {
    let gh = Recorded::default()
        .answer(
            "GET",
            LIST,
            r#"[{"id":41,"name":"plotplot: the default branch"}]"#,
        )
        .answer("GET", ONE, &ruleset_body());
    let gate = gate_with(Some(vec![job("check", "plotplot check --strict")]));

    let unapplied = apply_ruleset(&gh, &repo(), &gate).expect_err("refused");
    assert!(gh.writes().is_empty(), "{:?}", gh.calls());
    let text = unapplied_text(&unapplied);
    let lines: Vec<&str> = text.lines().collect();
    assert_eq!(lines.len(), 2, "{text}");
    assert_eq!(
        lines[1],
        "ruleset 41 already requires \"garden\", so master takes no merge until that workflow lands"
    );
}

#[test]
fn a_ruleset_of_the_stems_name_requiring_something_else_adds_no_deadlock_line() {
    let mut held = desired_ruleset();
    held["rules"][2]["parameters"]["required_status_checks"][0]["context"] =
        Value::from("plotplot check --strict");
    let gh = Recorded::default()
        .answer(
            "GET",
            LIST,
            r#"[{"id":41,"name":"plotplot: the default branch"}]"#,
        )
        .answer("GET", ONE, &held.to_string());
    let unapplied = apply_ruleset(&gh, &repo(), &gate_with(None)).expect_err("refused");
    assert_eq!(unapplied_text(&unapplied).lines().count(), 1);
    assert!(gh.writes().is_empty(), "{:?}", gh.calls());
}

#[test]
fn a_ruleset_requiring_the_check_that_is_not_enforced_adds_no_deadlock_line() {
    for enforcement in ["disabled", "evaluate"] {
        let mut held = desired_ruleset();
        held["enforcement"] = Value::from(enforcement);
        let gh = Recorded::default()
            .answer(
                "GET",
                LIST,
                r#"[{"id":41,"name":"plotplot: the default branch"}]"#,
            )
            .answer("GET", ONE, &held.to_string());
        let unapplied = apply_ruleset(&gh, &repo(), &gate_with(None)).expect_err("refused");
        assert_eq!(
            unapplied_text(&unapplied).lines().count(),
            1,
            "{enforcement}"
        );
    }
}

#[test]
fn rulesets_that_cannot_be_read_are_said_so_on_the_refusals_second_line() {
    let gh = Recorded::default().ran("GET", LIST, not_found());
    let unapplied = apply_ruleset(&gh, &repo(), &gate_with(None)).expect_err("refused");
    let text = unapplied_text(&unapplied);
    let lines: Vec<&str> = text.lines().collect();
    assert_eq!(lines.len(), 2, "{text}");
    assert_eq!(
        lines[1],
        "whether ruleset \"plotplot: the default branch\" already requires \"garden\" \
             could not be read: gh: Not Found (HTTP 404)"
    );
    assert!(gh.writes().is_empty(), "{:?}", gh.calls());
}

#[test]
fn a_gate_reporting_garden_proceeds_to_the_post() {
    let gh = Recorded::default()
        .answer("GET", LIST, "[]")
        .answer("POST", LIST, r#"{"id":41}"#);
    let gate = gate_with(Some(vec![job("garden", "garden")]));
    assert!(
        apply_ruleset(&gh, &repo(), &gate)
            .expect("applied")
            .is_some()
    );
    assert_eq!(
        gh.writes(),
        [("POST".to_owned(), LIST.to_owned(), Some(ruleset_body()))]
    );
}

// ------------------------------------------------------------ the doctor's fourth line

fn doctor_gh(workflow: Ran) -> Recorded {
    Recorded::default()
        .answer("GET", REPOSITORY, ABOUT)
        .answer("GET", RULES, IN_FORCE)
        .ran("RAW", WORKFLOW_ON_MAIN, workflow)
}

fn file(text: &str) -> Ran {
    Ran {
        code: 0,
        stdout: text.to_owned(),
        stderr: String::new(),
    }
}

#[test]
fn the_gate_job_line_is_ok_when_the_default_branchs_workflow_reports_garden() {
    let gh = doctor_gh(file(&crate::init::gate::workflow(false)));
    let findings = read(&gh, &repo());
    assert_eq!(
        verdicts(&findings),
        [
            ("required check", Verdict::Ok),
            ("force push", Verdict::Ok),
            ("deletion", Verdict::Ok),
            ("gate job", Verdict::Ok),
        ]
    );
    assert_eq!(
        findings[3].detail,
        "main's plotplot-check.yml reports garden"
    );
    assert!(gh.writes().is_empty());
    assert_eq!(gh.calls().len(), 3, "{:?}", gh.calls());
}

#[test]
fn the_gate_job_line_fails_naming_the_jobs_the_workflow_reports_instead() {
    let old = renamed(&crate::init::gate::workflow(true)).replace("\n  garden:\n", "\n  check:\n");
    let findings = read(&doctor_gh(file(&old)), &repo());
    assert_eq!(findings.len(), 4, "{findings:?}");
    assert_eq!(findings[3].check, "gate job");
    assert_eq!(findings[3].verdict, Verdict::Fail);
    assert_eq!(
        findings[3].detail,
        "main's .github/workflows/plotplot-check.yml names no job \"garden\" \
             (jobs: check, reported as \"plotplot check --strict\")"
    );
    assert!(
        findings[..3]
            .iter()
            .all(|finding| finding.verdict == Verdict::Ok)
    );
}

#[test]
fn the_gate_job_line_fails_when_the_default_branch_has_no_workflow() {
    let findings = read(&doctor_gh(not_found()), &repo());
    assert_eq!(findings[3].verdict, Verdict::Fail, "{findings:?}");
    assert_eq!(
        findings[3].detail,
        "main has no .github/workflows/plotplot-check.yml"
    );
}

#[test]
fn a_failed_read_of_the_workflow_is_unavailable_for_that_line_alone() {
    let findings = read(
        &doctor_gh(Ran {
            code: 1,
            stdout: String::new(),
            stderr: "gh: Bad credentials (HTTP 401)\n".to_owned(),
        }),
        &repo(),
    );
    assert_eq!(
        verdicts(&findings),
        [
            ("required check", Verdict::Ok),
            ("force push", Verdict::Ok),
            ("deletion", Verdict::Ok),
            ("gate job", Verdict::Unavailable),
        ]
    );
    assert_eq!(findings[3].detail, "gh: Bad credentials (HTTP 401)");
}
