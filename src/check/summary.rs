//! What `plotplot check` found, as the Markdown page a person reads beside a pull request.
//!
//! The same outcomes always give the same bytes. The words come out of the tree that was
//! judged, and on a pull request from a fork a stranger chose them, file names included, so
//! every one is escaped: a finding can say anything and can draw nothing.

use std::fmt::Write as _;

use super::{BLOCKED, CANNOT, GateOutcome, code};
use crate::error::one_line;
use crate::sarif::{self, Finding};

/// What GitHub accepts from one step, in bytes. A longer page is not shown at all.
pub const LIMIT: usize = 1024 * 1024;

/// What is kept free under the limit for what follows a full table: the names and the reasons
/// of the other gates, which [`LONGEST`] bounds.
const RESERVE: usize = 256 * 1024;

/// The most one name, reason or message may take, in bytes. A gate can print without end, and
/// one endless text would otherwise cost the reader the whole page.
const LONGEST: usize = 4 * 1024;

/// What stands after a text that was cut.
const CUT: &str = " (cut here; the log of this step has all of it)";

const TITLE: &str = "## plotplot check\n\n";

/// The page for a run whose gates were asked.
pub fn page(outcomes: &[GateOutcome], limit: usize) -> String {
    let room = limit.saturating_sub(RESERVE);
    let mut page = format!("{TITLE}{}\n", verdict(outcomes));
    for outcome in outcomes {
        match outcome {
            GateOutcome::Sarif(log) => {
                for (tool, findings) in sarif::findings(log) {
                    let _ = write!(page, "\n### {}\n\n", escaped(tool));
                    table(&mut page, &findings, room);
                }
            }
            GateOutcome::CouldNotRun { bed, problem } => {
                let _ = write!(
                    page,
                    "\n### {}\n\nCould not judge: {}\n",
                    escaped(bed),
                    escaped(problem)
                );
            }
        }
    }
    page
}

/// The page for a run that ended before any gate was asked.
pub fn refusal(problem: &str) -> String {
    format!("{TITLE}Could not judge: {}\n", escaped(problem))
}

/// The answer in one sentence, the same answer the exit code gives.
fn verdict(outcomes: &[GateOutcome]) -> String {
    if outcomes.is_empty() {
        return "No gate is planted here, so nothing was judged.".to_owned();
    }
    let blocks: usize = outcomes
        .iter()
        .map(|outcome| match outcome {
            GateOutcome::Sarif(log) => sarif::block_count(log),
            GateOutcome::CouldNotRun { .. } => 0,
        })
        .sum();
    let blocking = match blocks {
        1 => "1 finding blocks this change.".to_owned(),
        _ => format!("{blocks} findings block this change."),
    };
    match code(outcomes) {
        BLOCKED => blocking,
        CANNOT if blocks > 0 => format!("{blocking} Not every gate could judge it."),
        CANNOT => "Not every gate could judge this change, so it is not cleared.".to_owned(),
        _ => "Nothing blocks this change.".to_owned(),
    }
}

/// One tool's findings, as many as there is room for, and how many there was no room for.
fn table(page: &mut String, findings: &[Finding<'_>], room: usize) {
    if findings.is_empty() {
        page.push_str("No findings.\n");
        return;
    }
    page.push_str("| | Rule | Where | Finding |\n| --- | --- | --- | --- |\n");
    for (shown, finding) in findings.iter().enumerate() {
        let row = row(finding);
        if page.len() + row.len() > room {
            let _ = write!(
                page,
                "\n{} more did not fit here; the log of this step has them all.\n",
                findings.len() - shown
            );
            return;
        }
        page.push_str(&row);
    }
}

fn row(finding: &Finding<'_>) -> String {
    let answer = match finding.level {
        sarif::BLOCK_LEVEL => "**blocks**",
        sarif::WARNING_LEVEL => "warns",
        _ => "notes",
    };
    let place = match (finding.path, finding.line) {
        (Some(path), Some(line)) => format!("{}:{line}", escaped(path)),
        (Some(path), None) => escaped(path),
        (None, _) => String::new(),
    };
    format!(
        "| {answer} | {} | {place} | {} |\n",
        escaped(finding.rule),
        escaped(finding.message)
    )
}

/// Text on one line that GitHub shows as it is written: no cell ends early, and no tag,
/// image, mention, formula or link to another site is made of it. A text longer than
/// [`LONGEST`] is cut there and says so.
///
/// A backslash holds back Markdown itself. GitHub looks for mentions, issue numbers, formulas
/// and addresses once more in the finished page, where the backslash is gone, so the sign
/// each of those starts at stands in an element of its own.
fn escaped(text: &str) -> String {
    let mut safe = String::new();
    for c in one_line(&text.replace(char::is_control, " ")).chars() {
        let end = safe.len();
        if "@#$".contains(c) || (c == '.' && ends_in_www(&safe)) {
            let _ = write!(safe, "<span>{c}</span>");
        } else {
            if "\\`*_[]<>&|~!:".contains(c) {
                safe.push('\\');
            }
            safe.push(c);
        }
        if safe.len() > LONGEST {
            safe.truncate(end);
            safe.push_str(CUT);
            break;
        }
    }
    safe
}

fn ends_in_www(text: &str) -> bool {
    text.len()
        .checked_sub(3)
        .and_then(|start| text.get(start..))
        .is_some_and(|end| end.eq_ignore_ascii_case("www"))
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::{Value, json};

    fn gate(tool: &str, results: Value) -> GateOutcome {
        GateOutcome::Sarif(json!({
            "runs": [{ "tool": { "driver": { "name": tool } }, "results": results }]
        }))
    }

    fn result(level: &str, path: &str, message: &str) -> Value {
        json!({
            "ruleId": "T1",
            "level": level,
            "message": { "text": message },
            "locations": [{ "physicalLocation": {
                "artifactLocation": { "uri": path }, "region": { "startLine": 4 }
            } }]
        })
    }

    fn unable(bed: &str, problem: &str) -> GateOutcome {
        GateOutcome::CouldNotRun {
            bed: bed.to_owned(),
            problem: problem.to_owned(),
        }
    }

    #[test]
    fn each_tool_has_its_table_and_what_blocks_comes_first() {
        let outcomes = [
            gate(
                "weeder",
                json!([
                    result("note", "a.rs", "first"),
                    result("warning", "b.rs", "second"),
                    result("error", "c.rs", "third"),
                ]),
            ),
            gate("petals", json!([])),
        ];
        assert_eq!(
            page(&outcomes, LIMIT),
            "## plotplot check\n\n\
             1 finding blocks this change.\n\n\
             ### weeder\n\n\
             | | Rule | Where | Finding |\n\
             | --- | --- | --- | --- |\n\
             | **blocks** | T1 | c.rs:4 | third |\n\
             | warns | T1 | b.rs:4 | second |\n\
             | notes | T1 | a.rs:4 | first |\n\n\
             ### petals\n\n\
             No findings.\n"
        );
    }

    #[test]
    fn the_first_sentence_is_the_answer_the_exit_code_gives() {
        let blocks = || gate("weeder", json!([result("error", "a.rs", "x")]));
        let clean = || gate("weeder", json!([result("warning", "a.rs", "x")]));
        for (outcomes, says) in [
            (vec![], "No gate is planted here, so nothing was judged."),
            (vec![clean()], "Nothing blocks this change."),
            (vec![blocks(), blocks()], "2 findings block this change."),
            (
                vec![clean(), unable("petals", "gone")],
                "Not every gate could judge this change, so it is not cleared.",
            ),
            (
                vec![blocks(), unable("petals", "gone")],
                "1 finding blocks this change. Not every gate could judge it.",
            ),
        ] {
            assert_eq!(verdict(&outcomes), says);
        }
    }

    #[test]
    fn a_gate_that_could_not_judge_is_named_with_its_reason() {
        let page = page(&[unable("petals", "it printed\nnothing")], LIMIT);
        assert!(
            page.contains("### petals\n\nCould not judge: it printed nothing\n"),
            "{page}"
        );
    }

    #[test]
    fn text_from_the_tree_ends_no_cell_and_draws_nothing() {
        let hostile = "x | y\n\n# big ![a](https://b) <img src=c> `d` @e $f$ www.g\u{1b}[31m";
        let page = page(
            &[gate("weeder", json!([result("error", hostile, hostile)]))],
            LIMIT,
        );
        let safe = "x \\| y <span>#</span> big \\!\\[a\\](https\\://b) \\<img src=c\\> \\`d\\` \
                    <span>@</span>e <span>$</span>f<span>$</span> www<span>.</span>g \\[31m";
        assert!(
            page.ends_with(&format!("| **blocks** | T1 | {safe}:4 | {safe} |\n")),
            "{page}"
        );
    }

    #[test]
    fn a_page_too_long_for_github_is_cut_and_says_by_how_much() {
        let many: Vec<Value> = (0..5_000)
            .map(|n| result("error", "a.rs", &format!("{n} {}", "word ".repeat(60))))
            .collect();
        let whole = page(&[gate("weeder", json!(many))], usize::MAX);
        assert!(whole.len() > LIMIT, "the fixture is not long enough");

        let cut = page(
            &[gate("weeder", json!(many)), gate("petals", json!([]))],
            LIMIT,
        );
        assert!(cut.len() <= LIMIT, "{}", cut.len());
        let shown = cut.matches("| **blocks** |").count();
        assert!(
            cut.contains(&format!("\n{} more did not fit here", 5_000 - shown)),
            "{shown} shown"
        );
        assert!(cut.starts_with("## plotplot check\n\n5000 findings block this change.\n"));
        assert!(cut.ends_with("### petals\n\nNo findings.\n"));
    }

    #[test]
    fn a_reason_too_long_to_read_is_cut_and_says_so() {
        // The sign that takes the most room once it is escaped, from every gate at once, and
        // after a table that is full.
        let endless = "@".repeat(2_000_000);
        let many: Vec<Value> = (0..5_000)
            .map(|n| result("error", "a.rs", &format!("{n} {}", "word ".repeat(60))))
            .collect();
        let mut outcomes = vec![gate("weeder", json!(many))];
        outcomes.extend((0..10).map(|_| unable(&endless, &endless)));

        for page in [page(&outcomes, LIMIT), refusal(&endless)] {
            assert!(page.len() <= LIMIT, "{}", page.len());
            assert!(
                page.ends_with("<span>@</span> (cut here; the log of this step has all of it)\n"),
                "{}",
                &page[page.len() - 200..]
            );
        }
    }

    #[test]
    fn an_endless_finding_keeps_its_row_and_the_rows_after_it() {
        let endless = "word ".repeat(400_000);
        let findings = json!([
            result("error", "a.rs", &endless),
            result("error", "b.rs", "short"),
        ]);
        let page = page(&[gate("weeder", findings)], LIMIT);
        assert!(page.contains(&format!("{CUT} |\n| **blocks** | T1 | b.rs:4 | short |\n")));
    }

    #[test]
    fn a_reason_that_can_be_read_is_whole() {
        let reason = "word ".repeat(200);
        let page = page(&[unable("petals", &reason)], LIMIT);
        assert!(
            page.ends_with(&format!("{}\n", reason.trim_end())),
            "{page}"
        );
    }
}
