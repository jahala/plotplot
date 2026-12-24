//! The one ruleset the stem applies to the default branch: what it says, whether the one
//! GitHub holds says the same, and putting it there.

use serde_json::{Value, json};

use crate::platform::gate::Gate;
use crate::platform::gh::{Gh, call_line};
use crate::platform::{REQUIRED_CHECK, Repository, Unapplied, answer, reason};

/// What the stem calls the one ruleset it applies, and how it finds it again.
pub const RULESET_NAME: &str = "plotplot: the default branch";

/// The fields that decide what a ruleset enforces, and the only ones compared.
const COMPARED: [&str; 4] = ["target", "enforcement", "conditions", "rules"];

/// The ruleset `init --github` applies, as GitHub's rulesets API takes it.
///
/// Deletion and force pushes refused, and the pull request gate's check required, on the
/// default branch, with nobody allowed past. Linear history is deliberately absent: the law
/// merges every pull request with a merge commit, and GitHub's linear-history rule refuses
/// those.
pub fn desired_ruleset() -> Value {
    json!({
        "name": RULESET_NAME,
        "target": "branch",
        "enforcement": "active",
        "bypass_actors": [],
        "conditions": {"ref_name": {"include": ["~DEFAULT_BRANCH"], "exclude": []}},
        "rules": [
            {"type": "deletion"},
            {"type": "non_fast_forward"},
            {"type": "required_status_checks", "parameters": {
                "strict_required_status_checks_policy": false,
                "required_status_checks": [{"context": REQUIRED_CHECK}],
            }},
        ],
    })
}

/// The body on gh's stdin: compact JSON, keys in one order, the same bytes every run.
pub fn ruleset_body() -> String {
    desired_ruleset().to_string()
}

/// Whether a ruleset GitHub holds enforces what the desired one does.
///
/// Target, enforcement, conditions and rules are compared. GitHub hands a ruleset back with
/// fields of its own: an id, a source and links at the top, `do_not_enforce_on_create` beside
/// the status checks, an `integration_id` on a check (read 2026-09-11 off public rulesets).
/// Those are not differences, or every run would put the same body again. Every key the
/// desired ruleset names must hold an equal value, a key only GitHub adds is left out, and
/// every list must hold the same entries, in any order, and nothing more: a rule somebody
/// added, or one taken away, is a difference.
pub fn same_ruleset(held: &Value) -> bool {
    let desired = desired_ruleset();
    COMPARED
        .iter()
        .all(|field| match (desired.get(field), held.get(field)) {
            (Some(want), Some(have)) => covers(want, have),
            _ => false,
        })
}

/// Whether `have` says everything `want` says, in the sense [`same_ruleset`] gives.
fn covers(want: &Value, have: &Value) -> bool {
    match (want, have) {
        (Value::Object(want), Value::Object(have)) => want
            .iter()
            .all(|(key, value)| have.get(key).is_some_and(|held| covers(value, held))),
        (Value::Array(want), Value::Array(have)) => {
            if want.len() != have.len() {
                return false;
            }
            let mut taken = vec![false; have.len()];
            want.iter().all(|value| {
                let found = have.iter().enumerate().position(|(index, held)| {
                    taken.get(index) == Some(&false) && covers(value, held)
                });
                match found.and_then(|index| taken.get_mut(index)) {
                    Some(slot) => {
                        *slot = true;
                        true
                    }
                    None => false,
                }
            })
        }
        _ => want == have,
    }
}

/// The id of the ruleset called [`RULESET_NAME`] in the list GitHub answered.
///
/// # Errors
///
/// What is wrong with the answer when it is not a list of rulesets.
pub fn find_ruleset(list: &Value) -> std::result::Result<Option<u64>, String> {
    let rulesets = list
        .as_array()
        .ok_or_else(|| "the answer is not a list of rulesets".to_owned())?;
    for ruleset in rulesets {
        if ruleset.get("name").and_then(Value::as_str) == Some(RULESET_NAME) {
            return ruleset
                .get("id")
                .and_then(Value::as_u64)
                .map(Some)
                .ok_or_else(|| format!("the ruleset called \"{RULESET_NAME}\" carries no id"));
        }
    }
    Ok(None)
}

/// Apply the ruleset on `repository`: create it when it is absent, put the desired body to it
/// when it says something else, and leave it alone when it already says this.
///
/// `gate` is the pull request gate as the default branch holds it ([`crate::platform::gate::read_gate`]). A ruleset
/// requiring [`REQUIRED_CHECK`] is applied only when that gate already reports the check: a
/// rename lands the workflow on the default branch first, and the ruleset moves after. Asked
/// otherwise, it refuses before anything is listed, compared or written; the only calls a
/// refusal makes are the reads that say whether the stem's ruleset already requires the check.
///
/// `Ok(Some(line))` when a call changed the platform, `Ok(None)` when no call was needed.
///
/// # Errors
///
/// [`Unapplied::Ungated`] when the gate does not report the check, else [`Unapplied`] naming
/// the first call that did not do what it was for.
pub fn apply_ruleset(
    gh: &dyn Gh,
    repository: &Repository,
    gate: &Gate,
) -> std::result::Result<Option<String>, Unapplied> {
    if !gate.reports(REQUIRED_CHECK) {
        return Err(Unapplied::Ungated {
            gate: gate.clone(),
            deadlock: requiring(gh, repository),
        });
    }

    let slug = repository.slug();
    let list_path = format!("repos/{slug}/rulesets");
    let list = answer(gh, &list_path)?;
    let found = find_ruleset(&list.0).map_err(|problem| Unapplied::Unreadable {
        call: call_line("GET", &list_path),
        problem,
        ran: list.1,
    })?;

    let (method, path) = match found {
        None => ("POST", list_path),
        Some(id) => {
            let path = format!("repos/{slug}/rulesets/{id}");
            if same_ruleset(&answer(gh, &path)?.0) {
                return Ok(None);
            }
            ("PUT", path)
        }
    };

    let ran = gh.api(method, &path, Some(&ruleset_body()));
    if ran.code != 0 {
        return Err(Unapplied::Refused {
            call: call_line(method, &path),
            ran,
        });
    }
    Ok(Some(format!(
        "ruleset \"{RULESET_NAME}\" applied on {slug}"
    )))
}

/// The id of the stem's ruleset when it is enforced and already requires [`REQUIRED_CHECK`],
/// read with two read-only calls; gh's word when the rulesets could not be read. A ruleset that
/// is disabled or only evaluated blocks no merge, so it is no deadlock.
fn requiring(gh: &dyn Gh, repository: &Repository) -> std::result::Result<Option<u64>, String> {
    let slug = repository.slug();
    let (list, _) = answer(gh, &format!("repos/{slug}/rulesets")).map_err(|u| reason(&u))?;
    let Some(id) = find_ruleset(&list)? else {
        return Ok(None);
    };
    let (held, _) = answer(gh, &format!("repos/{slug}/rulesets/{id}")).map_err(|u| reason(&u))?;
    let enforced = held.get("enforcement").and_then(Value::as_str) == Some("active");
    let requires = enforced
        && held
            .get("rules")
            .and_then(Value::as_array)
            .into_iter()
            .flatten()
            .filter(|rule| {
                rule.get("type").and_then(Value::as_str) == Some("required_status_checks")
            })
            .any(|rule| contexts(rule).contains(&REQUIRED_CHECK));
    Ok(requires.then_some(id))
}

/// The contexts one `required_status_checks` rule requires.
pub(super) fn contexts(rule: &Value) -> Vec<&str> {
    rule.get("parameters")
        .and_then(|parameters| parameters.get("required_status_checks"))
        .and_then(Value::as_array)
        .into_iter()
        .flatten()
        .filter_map(|check| check.get("context").and_then(Value::as_str))
        .collect()
}
