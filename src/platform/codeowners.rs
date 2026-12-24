//! The stem's region of `.github/CODEOWNERS`.

use crate::error::{Error, Result};
use crate::layout;
use crate::plant::region;
use crate::plant::region::Markers;

/// Where the stem's lines in `.github/CODEOWNERS` start. Every line outside the region is
/// somebody else's.
pub const BEGIN: &str = "# plotplot:begin";
/// Where they end.
pub const END: &str = "# plotplot:end";

/// The paths the region names the owner for, in the order it names them: weeder's C1
/// guardrail files (the git hooks, the lock, the hard limits' files, weeder's own
/// configuration, the three harnesses' settings), the stem's own files, the pull request gate
/// and the map. Each is anchored at the root, and a directory ends in `/`.
pub const GUARDED: [&str; 12] = [
    "/.githooks/",
    "/garden.lock",
    "/garden.json",
    "/AGENTS.md",
    "/CLAUDE.md",
    "/weeder.toml",
    "/.claude/settings.json",
    "/.gemini/settings.json",
    "/.codex/hooks.json",
    "/.github/workflows/plotplot-check.yml",
    "/.github/CODEOWNERS",
    "/docs/tend/",
];

/// The stem's region of `.github/CODEOWNERS`: the markers, and one line per guarded path
/// naming `@owner`.
pub fn codeowners_region(owner: &str) -> String {
    let mut region = format!("{BEGIN}\n");
    for path in GUARDED {
        region.push_str(&format!("{path} @{owner}\n"));
    }
    region.push_str(END);
    region
}

/// `codeowners` with `region` planted in it, every line outside the markers left as it was.
///
/// # Errors
///
/// [`Error::Codeowners`] when the markers do not make exactly one region.
pub fn codeowners_in(codeowners: &str, region: &str) -> Result<String> {
    let markers = Markers {
        file: layout::CODEOWNERS,
        begin: BEGIN,
        end: END,
    };
    region::replace_in(codeowners, region, markers).map_err(|problem| Error::Codeowners { problem })
}
