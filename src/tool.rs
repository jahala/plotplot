//! What a vendor's tool call says: the shell script behind it, or the files it names.
//!
//! The three vendors and the MCP servers spell the same call differently. The spellings are
//! read here and nowhere else, so the deny list and the friction ledger see one call.

use serde_json::Value;

use crate::harness::{Harness, Payload};

/// The shell command behind a vendor's shell tool, when this payload is one.
///
/// Claude's `Bash`, Gemini's `run_shell_command` and Codex's `shell`. Codex passes an argv
/// array; `["bash", "-lc", "<script>"]` is unwrapped to the script, because the script is
/// what a rule reads.
pub fn shell_command(payload: &Payload) -> Option<String> {
    if !is_shell_tool(payload.harness, payload.tool_name.as_deref()?) {
        return None;
    }
    let command = payload.tool_input.as_ref()?.get("command")?;
    if let Some(text) = command.as_str() {
        return Some(text.to_owned());
    }
    let words: Vec<&str> = command
        .as_array()?
        .iter()
        .filter_map(Value::as_str)
        .collect();
    match words.split_first() {
        Some((shell, rest))
            if matches!(*shell, "bash" | "sh" | "zsh")
                && rest
                    .first()
                    .is_some_and(|flag| flag.starts_with('-') && flag.contains('c')) =>
        {
            rest.get(1).map(|script| (*script).to_owned())
        }
        Some(_) => Some(words.join(" ")),
        None => None,
    }
}

/// Whether this vendor calls its shell tool by this name.
///
/// Codex has two names for one tool: its hook documentation shows `shell` with an argv
/// array, and the installed 0.133.0 sends `Bash` with the script as one string (captured
/// from a live session on 2026-09-09; `tests/fixtures/payloads/codex/bash-PreToolUse.json`).
/// Both are read, because a shell call the stem does not recognise is a hard limit that
/// never fires.
pub fn is_shell_tool(harness: Harness, tool: &str) -> bool {
    matches!(
        (harness, tool),
        (Harness::Claude, "Bash")
            | (Harness::Gemini, "run_shell_command")
            | (Harness::Codex, "shell" | "Bash")
    )
}

/// A tool name with an MCP prefix removed: `mcp__tilth__tilth_read` reads as `tilth_read`.
pub fn bare_tool_name(tool: &str) -> &str {
    let Some(rest) = tool.strip_prefix("mcp__") else {
        return tool;
    };
    match rest.rsplit("__").next() {
        Some(bare) if !bare.is_empty() => bare,
        _ => tool,
    }
}

/// Every path a tool input names, under the keys the three vendors and tilth use.
pub fn input_paths(input: &Value) -> Vec<String> {
    let mut paths = Vec::new();
    for key in ["file_path", "absolute_path", "path", "filePath"] {
        if let Some(text) = input.get(key).and_then(Value::as_str) {
            paths.push(text.to_owned());
        }
    }
    if let Some(list) = input.get("paths").and_then(Value::as_array) {
        paths.extend(list.iter().filter_map(Value::as_str).map(str::to_owned));
    }
    if let Some(patch) = input.get("patch").and_then(Value::as_str) {
        paths.extend(patch_paths(patch));
    }
    paths.sort();
    paths.dedup();
    paths
}

/// The files a Codex `apply_patch` names, from its `*** … File:` lines and nothing else.
pub fn patch_paths(patch: &str) -> Vec<String> {
    patch
        .lines()
        .filter_map(|line| {
            let rest = line.strip_prefix("*** ")?;
            for verb in ["Update File:", "Add File:", "Delete File:"] {
                if let Some(path) = rest.strip_prefix(verb) {
                    return Some(path.trim().to_owned());
                }
            }
            None
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::harness::parse_payload;
    use serde_json::json;
    use std::path::Path;

    fn fixture(harness: Harness, name: &str) -> Payload {
        let path = Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("tests/fixtures/payloads")
            .join(harness.name())
            .join(format!("{name}.json"));
        let json =
            std::fs::read_to_string(&path).unwrap_or_else(|e| panic!("{}: {e}", path.display()));
        parse_payload(harness, &json).unwrap_or_else(|e| panic!("{}: {e}", path.display()))
    }

    fn tool_payload(harness: Harness, event: &str, tool: &str, input: Value) -> Payload {
        let json = json!({"hook_event_name": event, "tool_name": tool, "tool_input": input});
        parse_payload(harness, &json.to_string()).expect("a parsed payload")
    }

    fn claude_post(tool: &str, input: Value) -> Payload {
        tool_payload(Harness::Claude, "PostToolUse", tool, input)
    }

    #[test]
    fn a_codex_shell_payload_reads_as_the_script_it_runs() {
        let payload = fixture(Harness::Codex, "PreToolUse");
        assert_eq!(
            shell_command(&payload).as_deref(),
            Some("cargo fmt --check")
        );

        let payload = tool_payload(
            Harness::Codex,
            "PreToolUse",
            "shell",
            json!({"command": ["ls", "-la"]}),
        );
        assert_eq!(shell_command(&payload).as_deref(), Some("ls -la"));

        let payload = claude_post("Read", json!({"file_path": "a"}));
        assert_eq!(shell_command(&payload), None);
    }

    /// Codex 0.133.0 calls its shell tool `Bash` and passes the script as one string, which
    /// is not the `shell` with an argv array its own hook documentation shows. The payload
    /// this reads was captured from the installed binary on 2026-09-09 by `doctor --live`;
    /// a `Bash` the stem does not recognise is a hard limit that never fires.
    #[test]
    fn codex_calls_its_shell_tool_bash_and_the_stem_reads_it() {
        let payload = fixture(Harness::Codex, "bash-PreToolUse");
        assert_eq!(payload.tool_name.as_deref(), Some("Bash"));
        assert_eq!(
            shell_command(&payload).as_deref(),
            Some("git commit --no-verify -m probe")
        );
    }

    #[test]
    fn an_mcp_tool_reads_as_the_tool_behind_the_prefix() {
        assert_eq!(bare_tool_name("mcp__tilth__tilth_read"), "tilth_read");
        assert_eq!(bare_tool_name("tilth_read"), "tilth_read");
        assert_eq!(bare_tool_name("Read"), "Read");
        assert_eq!(bare_tool_name("mcp__"), "mcp__");
    }
}
