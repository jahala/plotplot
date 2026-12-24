//! What `doctor --platform` reads back from GitHub, with read-only calls.

use serde_json::Value;

use crate::error::one_line;
use crate::platform::gate::{Gate, branch_segment, read_gate};
use crate::platform::gh::{Gh, call_line};
use crate::platform::ruleset::contexts;
use crate::platform::{About, REQUIRED_CHECK, Repository, about, policy, reason};
use crate::table::{LiveFinding, Verdict};

/// The four questions `doctor --platform` asks, in the order it prints the answers: the three
/// rules in force on the default branch, then whether the gate there reports the check they
/// require. A public repository is asked a fifth, [`policy::CHECK`].
pub const READ_BACK: [&str; 4] = ["required check", "force push", "deletion", "gate job"];

/// The one line the platform table carries when nothing could be read.
pub const UNAVAILABLE: &str = "platform";

/// The platform table when nothing could be read: one line saying why. Never a guess.
pub fn unavailable(reason: impl Into<String>) -> Vec<LiveFinding> {
    vec![LiveFinding {
        check: UNAVAILABLE,
        verdict: Verdict::Unavailable,
        detail: reason.into(),
    }]
}

/// Ask GitHub which rules are in force on the default branch and whether the gate there
/// reports the check they require, with three read-only calls, and read the answers back as
/// the platform table. On a public repository, ask too whether a policy lets the gate run.
///
/// The branch and the rules come first, and without either the table is one `unavailable`
/// line. The workflow is read last; a read of it that fails for a reason other than a missing
/// file makes that line alone `unavailable`.
pub fn read(gh: &dyn Gh, repository: &Repository) -> Vec<LiveFinding> {
    let About {
        default_branch: branch,
        public,
    } = match about(gh, repository) {
        Ok(about) => about,
        Err(unread) => return unavailable(reason(&unread)),
    };
    let path = format!(
        "repos/{}/rules/branches/{}",
        repository.slug(),
        branch_segment(&branch)
    );
    let rules = match read_only(gh, &path) {
        Ok(rules) => rules,
        Err(reason) => return unavailable(reason),
    };
    let mut findings = read_back(&branch, &rules);
    if findings.iter().any(|finding| finding.check == UNAVAILABLE) {
        return findings;
    }
    findings.push(match read_gate(gh, repository, &branch) {
        Ok(gate) => gate_line(&gate),
        Err(unread) => LiveFinding {
            check: READ_BACK[3],
            verdict: Verdict::Unavailable,
            detail: reason(&unread),
        },
    });
    if public {
        findings.push(policy::policy_line(gh, repository));
    }
    findings
}

/// The gate as the default branch holds it, read back as the table's `gate job` line.
pub fn gate_line(gate: &Gate) -> LiveFinding {
    if gate.reports(REQUIRED_CHECK) {
        let file = crate::layout::WORKFLOW
            .rsplit('/')
            .next()
            .unwrap_or(crate::layout::WORKFLOW);
        finding(
            READ_BACK[3],
            true,
            format!("{}'s {file} reports {REQUIRED_CHECK}", gate.branch),
        )
    } else {
        finding(READ_BACK[3], false, gate.missing())
    }
}

/// One read-only call: the answer, or gh's first line when the call failed.
fn read_only(gh: &dyn Gh, path: &str) -> std::result::Result<Value, String> {
    let ran = gh.api("GET", path, None);
    if ran.code != 0 {
        return Err(ran
            .first_line()
            .map(str::to_owned)
            .unwrap_or_else(|| format!("{} exited {}", call_line("GET", path), ran.code)));
    }
    serde_json::from_str(&ran.stdout).map_err(|error| {
        format!(
            "{} answered what is not JSON: {}",
            call_line("GET", path),
            one_line(&error.to_string())
        )
    })
}

/// The rules in force on `branch`, as GitHub's `rules/branches` endpoint lists them, read
/// back as the first three answers [`READ_BACK`] names.
pub fn read_back(branch: &str, rules: &Value) -> Vec<LiveFinding> {
    let Some(rules) = rules.as_array() else {
        return unavailable(format!("the rules in force on {branch} are not a list"));
    };
    let of_type = |kind: &str| -> Vec<&Value> {
        rules
            .iter()
            .filter(|rule| rule.get("type").and_then(Value::as_str) == Some(kind))
            .collect()
    };

    let checks = of_type("required_status_checks");
    let required = match checks
        .iter()
        .find(|rule| contexts(rule).contains(&REQUIRED_CHECK))
    {
        Some(rule) => finding(
            READ_BACK[0],
            true,
            format!("{branch} requires {REQUIRED_CHECK}{}", from(rule)),
        ),
        None => {
            let found: Vec<&str> = checks.iter().flat_map(|rule| contexts(rule)).collect();
            let found = if found.is_empty() {
                "none".to_owned()
            } else {
                found.join(", ")
            };
            finding(
                READ_BACK[0],
                false,
                format!("{branch} requires {found} instead of {REQUIRED_CHECK}"),
            )
        }
    };

    let force = match of_type("non_fast_forward").first() {
        Some(rule) => finding(
            READ_BACK[1],
            true,
            format!("{branch} refuses force pushes{}", from(rule)),
        ),
        None => finding(
            READ_BACK[1],
            false,
            format!("{branch} takes force pushes: no non_fast_forward rule is in force"),
        ),
    };

    let deletion = match of_type("deletion").first() {
        Some(rule) => finding(
            READ_BACK[2],
            true,
            format!("{branch} refuses deletion{}", from(rule)),
        ),
        None => finding(
            READ_BACK[2],
            false,
            format!("{branch} can be deleted: no deletion rule is in force"),
        ),
    };

    vec![required, force, deletion]
}

/// `, from ruleset <id>`, naming where a rule in force came from.
pub(super) fn from(rule: &Value) -> String {
    match rule.get("ruleset_id").and_then(Value::as_u64) {
        Some(id) => format!(", from ruleset {id}"),
        None => ", from a rule naming no ruleset".to_owned(),
    }
}

pub(super) fn finding(check: &'static str, ok: bool, detail: String) -> LiveFinding {
    LiveFinding {
        check,
        verdict: if ok { Verdict::Ok } else { Verdict::Fail },
        detail,
    }
}
