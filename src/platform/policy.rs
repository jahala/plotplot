//! The Actions policy a public repository needs before its pull request gate may run.
//!
//! The gate runs on `pull_request_target`, so the base branch's copy of it judges a pull
//! request. GitHub blocks that event on a public repository unless an Actions policy allows
//! it, and a run it blocks ends in `startup_failure` without reporting: a ruleset requiring
//! the check would then let no pull request merge (jahala/plotplot issue 303). The policy the
//! stem writes names the gate's own file, so no other workflow gains the event.

use serde_json::{Value, json};

use super::gh::{Gh, call_line};
use super::readback::finding;
use super::{Repository, Unapplied, answer, reason};
use crate::layout::WORKFLOW;
use crate::table::{LiveFinding, Verdict};

/// The name the stem's policy carries on the platform.
pub const POLICY_NAME: &str = "plotplot: the gate may judge pull requests";

/// The event the gate runs on.
pub const EVENT: &str = "pull_request_target";

/// The name of the policy's line in the platform table.
pub const CHECK: &str = "gate policy";

/// The pattern GitHub takes for every workflow.
const EVERY_WORKFLOW: &str = "~ALL";

/// The policy `init --github` creates, as GitHub's Actions policies API takes it.
pub fn desired_policy() -> Value {
    json!({
        "name": POLICY_NAME,
        "enforcement": "active",
        "conditions": {"workflow_path": {"include": [WORKFLOW], "exclude": []}},
        "rules": [{"type": "restrict_action_events", "parameters": {"allowed_events": [EVENT]}}]
    })
}

/// Whether `policy`, as GitHub answers one, lets the gate run on [`EVENT`]: it is enforced,
/// it covers the gate's file, and that event is among those it allows.
pub fn allows_the_gate(policy: &Value) -> bool {
    policy.get("enforcement").and_then(Value::as_str) == Some("active")
        && covers_the_gate(policy)
        && policy
            .get("rules")
            .and_then(Value::as_array)
            .into_iter()
            .flatten()
            .filter(|rule| {
                rule.get("type").and_then(Value::as_str) == Some("restrict_action_events")
            })
            .any(|rule| strings(rule.pointer("/parameters/allowed_events")).contains(&EVENT))
}

/// Whether a policy's conditions reach the gate's file. A policy with no condition, or with
/// nothing included, reaches every workflow it does not exclude.
fn covers_the_gate(policy: &Value) -> bool {
    let named = |list: &str| strings(policy.pointer(&format!("/conditions/workflow_path/{list}")));
    let included = named("include");
    (included.is_empty() || included.into_iter().any(matches_the_gate))
        && !named("exclude").into_iter().any(matches_the_gate)
}

/// Whether one of GitHub's path patterns matches the gate's file: `*` stays inside a folder,
/// `**` crosses them.
fn matches_the_gate(pattern: &str) -> bool {
    fn glob(pattern: &str, path: &str) -> bool {
        if let Some(rest) = pattern.strip_prefix("**") {
            return ends(path, |_| true).any(|end| glob(rest, end));
        }
        if let Some(rest) = pattern.strip_prefix('*') {
            return ends(path, |c| c != '/').any(|end| glob(rest, end));
        }
        match (pattern.chars().next(), path.chars().next()) {
            (None, None) => true,
            (Some(want), Some(have)) if want == have => {
                glob(&pattern[want.len_utf8()..], &path[have.len_utf8()..])
            }
            _ => false,
        }
    }
    /// What is left of `path` after a wildcard took none, one or more characters it may take.
    fn ends(path: &str, may_take: fn(char) -> bool) -> impl Iterator<Item = &str> {
        let taken = path.chars().take_while(move |c| may_take(*c)).count();
        path.char_indices()
            .map(|(at, _)| at)
            .chain([path.len()])
            .take(taken + 1)
            .map(|at| &path[at..])
    }
    pattern == EVERY_WORKFLOW || glob(pattern, WORKFLOW)
}

fn strings(list: Option<&Value>) -> Vec<&str> {
    list.and_then(Value::as_array)
        .into_iter()
        .flatten()
        .filter_map(Value::as_str)
        .collect()
}

/// The name of a policy in force on `repository` that lets the gate run, or `None` when none
/// does. Policies set by the organisation count: GitHub lists them with the repository's own.
///
/// # Errors
///
/// [`Unapplied`] naming the call that could not be made or read.
fn allowing(
    gh: &dyn Gh,
    repository: &Repository,
) -> std::result::Result<Option<String>, Unapplied> {
    let path = format!("{}?per_page=100", policies_path(repository));
    let (list, ran) = answer(gh, &path)?;
    let Some(listed) = list.get("policies").and_then(Value::as_array) else {
        return Err(Unapplied::Unreadable {
            call: call_line("GET", &path),
            problem: "it lists no policies".to_owned(),
            ran,
        });
    };
    // The list names each policy without its rules, so each is read for what it allows.
    for id in listed
        .iter()
        .filter_map(|policy| policy.get("id")?.as_u64())
    {
        let (policy, _) = answer(gh, &format!("{}/{id}", policies_path(repository)))?;
        if allows_the_gate(&policy) {
            let name = policy.get("name").and_then(Value::as_str);
            return Ok(Some(name.unwrap_or("a policy with no name").to_owned()));
        }
    }
    Ok(None)
}

fn policies_path(repository: &Repository) -> String {
    format!("repos/{}/actions/policies", repository.slug())
}

/// Create the policy that lets the gate run on `repository`, unless one in force already does.
///
/// `Ok(Some(line))` when it was created, `Ok(None)` when no call was needed.
///
/// # Errors
///
/// [`Unapplied`] naming the first call that did not do what it was for.
pub fn apply_policy(
    gh: &dyn Gh,
    repository: &Repository,
) -> std::result::Result<Option<String>, Unapplied> {
    if allowing(gh, repository)?.is_some() {
        return Ok(None);
    }
    let path = policies_path(repository);
    let ran = gh.api("POST", &path, Some(&desired_policy().to_string()));
    if ran.code != 0 {
        return Err(Unapplied::Refused {
            call: call_line("POST", &path),
            ran,
        });
    }
    Ok(Some(format!(
        "Actions policy \"{POLICY_NAME}\" created on {}",
        repository.slug()
    )))
}

/// The platform table's line for a public repository: whether a policy lets the gate run.
pub fn policy_line(gh: &dyn Gh, repository: &Repository) -> LiveFinding {
    match allowing(gh, repository) {
        Ok(Some(name)) => finding(CHECK, true, format!("\"{name}\" allows {EVENT}")),
        Ok(None) => finding(
            CHECK,
            false,
            format!(
                "no Actions policy allows {EVENT} for {WORKFLOW}, so GitHub blocks the gate on \
                 this public repository; run plotplot init --github"
            ),
        ),
        Err(unread) => LiveFinding {
            check: CHECK,
            verdict: Verdict::Unavailable,
            detail: reason(&unread),
        },
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::platform::gh::recorded::Recorded;
    use crate::process::Ran;

    const POLICIES: &str = "repos/example-owner/example-repo/actions/policies";
    const LISTED: &str = "repos/example-owner/example-repo/actions/policies?per_page=100";
    const ONE: &str = "repos/example-owner/example-repo/actions/policies/40260";

    /// GitHub's own answers for a repository with one policy, read on 2026-12-24 from
    /// jahala/plotplot with the owner's name and the links taken out.
    const LIST: &str = r#"{"total_count":1,"policies":[{"id":40260,"name":"the gate may judge",
        "target":"actions","source_type":"Repository","source":"example-owner/example-repo",
        "enforcement":"active","created_at":"2026-12-24T19:03:34.387+01:00"}]}"#;
    const POLICY: &str = r#"{"id":40260,"name":"the gate may judge","target":"actions",
        "source_type":"Repository","source":"example-owner/example-repo","enforcement":"active",
        "conditions":{"workflow_path":{"exclude":[],"include":[".github/workflows/plotplot-check.yml"]}},
        "rules":[{"type":"restrict_action_events","parameters":{"allowed_events":["pull_request_target"]}}]}"#;

    fn repo() -> Repository {
        Repository {
            owner: "example-owner".to_owned(),
            name: "example-repo".to_owned(),
        }
    }

    fn policy() -> Value {
        serde_json::from_str(POLICY).expect("the recorded policy")
    }

    #[test]
    fn the_policy_github_hands_back_and_the_one_the_stem_writes_both_allow_the_gate() {
        assert!(allows_the_gate(&policy()));
        assert!(allows_the_gate(&desired_policy()));
    }

    #[test]
    fn a_policy_that_is_off_names_another_event_or_another_file_does_not_allow_it() {
        for (at, value) in [
            ("/enforcement", json!("evaluate")),
            ("/rules/0/parameters/allowed_events", json!(["push"])),
            ("/rules/0/type", json!("restrict_actions_actors")),
            (
                "/conditions/workflow_path/include",
                json!([".github/workflows/stem.yml"]),
            ),
            (
                "/conditions/workflow_path/include",
                json!([".github/*.yml"]),
            ),
            ("/conditions/workflow_path/exclude", json!([WORKFLOW])),
            ("/conditions/workflow_path/exclude", json!([".github/**"])),
        ] {
            let mut policy = policy();
            *policy.pointer_mut(at).expect("a place in the policy") = value.clone();
            assert!(!allows_the_gate(&policy), "{at} = {value}");
        }
    }

    #[test]
    fn a_policy_for_every_workflow_or_a_pattern_that_matches_covers_the_gate() {
        for include in [
            json!([]),
            json!(["~ALL"]),
            json!([".github/workflows/*"]),
            json!([".github/workflows/plotplot-*.yml"]),
            json!(["**/plotplot-check.yml"]),
        ] {
            let mut policy = policy();
            policy["conditions"]["workflow_path"]["include"] = include.clone();
            assert!(allows_the_gate(&policy), "{include}");
        }
        let mut everywhere = policy();
        everywhere["conditions"] = json!({});
        assert!(allows_the_gate(&everywhere));
    }

    #[test]
    fn a_repository_with_no_policy_gets_one_and_a_repository_that_has_one_is_left_alone() {
        let gh = Recorded::default()
            .answer("GET", LISTED, r#"{"total_count":0,"policies":[]}"#)
            .answer("POST", POLICIES, r#"{"id":7}"#);
        let line = apply_policy(&gh, &repo()).expect("a policy");
        assert!(line.expect("a change").contains(POLICY_NAME));
        let writes = gh.writes();
        assert_eq!(writes.len(), 1);
        let body = writes[0].2.as_deref().expect("a body");
        assert_eq!(
            serde_json::from_str::<Value>(body).expect("json"),
            desired_policy()
        );

        let gh = Recorded::default()
            .answer("GET", LISTED, LIST)
            .answer("GET", ONE, POLICY);
        assert_eq!(apply_policy(&gh, &repo()), Ok(None));
        assert!(gh.writes().is_empty());
    }

    #[test]
    fn the_table_says_which_policy_allows_the_gate_that_none_does_or_that_it_could_not_ask() {
        let gh = Recorded::default()
            .answer("GET", LISTED, LIST)
            .answer("GET", ONE, POLICY);
        let line = policy_line(&gh, &repo());
        assert_eq!((line.check, line.verdict), (CHECK, Verdict::Ok));
        assert!(
            line.detail.contains("the gate may judge"),
            "{}",
            line.detail
        );

        let gh = Recorded::default().answer("GET", LISTED, r#"{"total_count":0,"policies":[]}"#);
        let line = policy_line(&gh, &repo());
        assert_eq!(line.verdict, Verdict::Fail);
        assert!(
            line.detail.contains("plotplot init --github"),
            "{}",
            line.detail
        );

        let gh = Recorded::default().ran(
            "GET",
            LISTED,
            Ran {
                code: 1,
                stdout: String::new(),
                stderr: "gh: Must have admin rights to Repository. (HTTP 403)\n".to_owned(),
            },
        );
        let line = policy_line(&gh, &repo());
        assert_eq!(line.verdict, Verdict::Unavailable);
        assert!(line.detail.contains("HTTP 403"), "{}", line.detail);
    }
}
