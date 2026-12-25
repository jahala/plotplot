//! What this repository's own GitHub workflows may cost: every job has a time limit, so a stuck
//! one cannot hold a hosted machine for GitHub's six hours, and nothing runs on a timer. And whom
//! the gate lets in: a pull request from a fork is judged like any other.

use std::path::Path;

/// The jobs of a workflow that set no `timeout-minutes`, by the key each is written under.
fn unlimited(workflow: &str) -> Vec<String> {
    let mut jobs: Vec<(String, bool)> = Vec::new();
    let mut inside = false;
    for line in workflow.lines() {
        if line.trim_start().starts_with('#') {
            continue;
        }
        if !line.starts_with(' ') && !line.is_empty() {
            inside = line == "jobs:";
        } else if inside && line.starts_with("  ") && !line.starts_with("   ") {
            if let Some(key) = line.trim().strip_suffix(':') {
                jobs.push((key.to_owned(), false));
            }
        } else if inside && line.starts_with("    timeout-minutes: ") {
            if let Some(job) = jobs.last_mut() {
                job.1 = true;
            }
        }
    }
    assert!(!jobs.is_empty(), "no job was read from:\n{workflow}");
    jobs.into_iter()
        .filter(|(_, limited)| !limited)
        .map(|(key, _)| key)
        .collect()
}

#[test]
fn a_job_without_a_limit_is_named() {
    let workflow = "on:\n  push:\njobs:\n  # a note:\n  fast:\n    timeout-minutes: 5\n  slow:\n    steps:\n      - name: x\n        timeout-minutes: 5\n";
    assert_eq!(unlimited(workflow), ["slow"]);
}

#[test]
fn every_job_has_a_time_limit_and_no_workflow_runs_on_a_timer() {
    let dir = Path::new(env!("CARGO_MANIFEST_DIR")).join(".github/workflows");
    let mut read = 0;
    for entry in std::fs::read_dir(&dir).expect("the workflows directory is readable") {
        let path = entry.expect("a workflow's entry is readable").path();
        let workflow = std::fs::read_to_string(&path).expect("a workflow is readable");
        let bare = unlimited(&workflow);
        assert!(
            bare.is_empty(),
            "{}: no timeout-minutes on {bare:?}",
            path.display()
        );
        assert!(
            !workflow.lines().any(|line| line.trim() == "schedule:"),
            "{} runs on a timer",
            path.display()
        );
        read += 1;
    }
    assert!(read > 0, "no workflow was read in {}", dir.display());
}

/// Whether a workflow turns a fork's pull request away: it runs on `pull_request_target` and a
/// checkout step takes the pull request without the input GitHub asks for. Every version of the
/// action refuses, v2 to v7, since the July 2026 releases, so no version is read here.
fn turns_forks_away(workflow: &str) -> bool {
    let judged_by_base = workflow
        .lines()
        .any(|line| line.trim() == "pull_request_target:");
    judged_by_base
        && workflow.split("\n      - ").any(|step| {
            let sets = |setting: &str| step.lines().any(|line| line.trim() == setting);
            step.contains("uses: actions/checkout@")
                && step
                    .lines()
                    .any(|line| line.trim().starts_with("ref: refs/pull/"))
                && !sets("allow-unsafe-pr-checkout: true")
        })
}

#[test]
fn a_checkout_that_turns_a_forks_pull_request_away_is_seen() {
    let workflow = |on: &str, input: &str| {
        format!(
            "on:\n  {on}:\njobs:\n  garden:\n    steps:\n      - uses: actions/checkout@v5\n        with:\n          ref: refs/pull/1/merge\n{input}      - run: x\n"
        )
    };
    let allowed = "          allow-unsafe-pr-checkout: true\n";
    let noted = "          # allow-unsafe-pr-checkout: true\n";
    assert!(turns_forks_away(&workflow("pull_request_target", "")));
    assert!(turns_forks_away(&workflow("pull_request_target", noted)));
    assert!(!turns_forks_away(&workflow("pull_request_target", allowed)));
    assert!(!turns_forks_away(&workflow("pull_request", "")));
}

#[test]
fn a_forks_pull_request_reaches_the_gate_here_and_where_init_plants_it() {
    let own = Path::new(env!("CARGO_MANIFEST_DIR")).join(plotplot::layout::WORKFLOW);
    let own = std::fs::read_to_string(own).expect("this repository's gate is readable");
    assert!(!turns_forks_away(&own), "{own}");
    for own_stem in [true, false] {
        let planted = plotplot::init::gate::workflow(own_stem);
        assert!(!turns_forks_away(&planted), "{planted}");
    }
}
