//! The table `doctor` prints for what it had to ask somebody else: a live session, or GitHub.
//!
//! Three answers rather than two, because the one asked may not be there to answer.

use std::fmt::Write as _;

/// What live mode can say about one question.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Verdict {
    /// Proved, by a file the dispatcher wrote.
    Ok,
    /// The session ran and the proof is not there.
    Fail,
    /// No session to judge: the harness is not planted here, or the vendor would not run.
    Unavailable,
}

impl Verdict {
    /// The word the table prints.
    pub fn as_str(self) -> &'static str {
        match self {
            Verdict::Ok => "ok",
            Verdict::Fail => "fail",
            Verdict::Unavailable => "unavailable",
        }
    }
}

impl std::fmt::Display for Verdict {
    fn fmt(&self, out: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        out.write_str(self.as_str())
    }
}

/// One live question, its answer, and the record or the reason behind it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct LiveFinding {
    pub check: &'static str,
    pub verdict: Verdict,
    pub detail: String,
}

/// The live table: check, verdict, detail, in three aligned columns.
pub fn render(findings: &[LiveFinding]) -> String {
    let width = findings
        .iter()
        .map(|finding| finding.check.len())
        .max()
        .unwrap_or_default();

    let mut table = String::new();
    for finding in findings {
        let _ = writeln!(
            table,
            "{:width$}  {:11}  {}",
            finding.check,
            finding.verdict.as_str(),
            finding.detail
        );
    }
    table
}

/// Whether any live question was answered `fail`: a session that ran and did not prove.
///
/// `unavailable` is not a failure. A vendor that will not run is a fact about the machine,
/// and reporting it as a broken stem would teach a reader to ignore the exit code.
pub fn failed(findings: &[LiveFinding]) -> bool {
    findings
        .iter()
        .any(|finding| finding.verdict == Verdict::Fail)
}
