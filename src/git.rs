//! git, run as a program.
//!
//! The stem talks to git through the binary rather than a library, so what a hook sees and
//! what this reads are the same git, with the same configuration and the same includes.

use std::io::Write;
use std::path::Path;
use std::process::{Command, Output, Stdio};

use crate::error::{Error, Result, one_line};

/// Run git in `root` and hand back whatever it said, however it exited.
///
/// # Errors
///
/// [`Error::Git`] when git could not be run.
pub fn output(root: &Path, args: &[&str]) -> Result<Output> {
    command(root, args)
        .stdin(Stdio::null())
        .output()
        .map_err(|source| could_not_run(root, args, &source))
}

/// Run git in `root` and hand back its stdout, refusing anything but success.
///
/// # Errors
///
/// [`Error::Git`] when git could not be run or exited non-zero, carrying what it said.
pub fn text(root: &Path, args: &[&str]) -> Result<String> {
    succeeded(root, args, &output(root, args)?)
}

/// As [`text`], with `input` on git's stdin.
///
/// # Errors
///
/// [`Error::Git`] when git could not be run, did not take the input or exited non-zero.
pub fn text_from(root: &Path, args: &[&str], input: &str) -> Result<String> {
    let failed = |source: std::io::Error| could_not_run(root, args, &source);
    let mut child = command(root, args)
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .map_err(failed)?;
    // The pipe closes when `stdin` drops, which is how git knows the input has ended.
    let written = child
        .stdin
        .take()
        .map_or(Ok(()), |mut stdin| stdin.write_all(input.as_bytes()));
    let output = child.wait_with_output().map_err(failed)?;
    let said = succeeded(root, args, &output)?;
    written.map_err(failed)?;
    Ok(said)
}

/// The error for a git command that ran and refused.
pub fn refused(root: &Path, args: &[&str], output: &Output) -> Error {
    let said = one_line(&String::from_utf8_lossy(&output.stderr));
    Error::Git {
        command: spelled(root, args),
        stderr: match (said.is_empty(), output.status.code()) {
            (false, _) => said,
            (true, Some(code)) => format!("git exited {code} and said nothing"),
            (true, None) => "git was killed by a signal".to_owned(),
        },
    }
}

fn succeeded(root: &Path, args: &[&str], output: &Output) -> Result<String> {
    if !output.status.success() {
        return Err(refused(root, args, output));
    }
    Ok(String::from_utf8_lossy(&output.stdout).into_owned())
}

fn command(root: &Path, args: &[&str]) -> Command {
    let mut command = Command::new("git");
    command.arg("-C").arg(root).args(args);
    command
}

fn could_not_run(root: &Path, args: &[&str], source: &std::io::Error) -> Error {
    Error::Git {
        command: spelled(root, args),
        stderr: one_line(&source.to_string()),
    }
}

/// The command as an error names it.
pub fn spelled(root: &Path, args: &[&str]) -> String {
    format!("git -C {} {}", root.display(), args.join(" "))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_command_line_an_error_names_is_the_one_that_ran() {
        assert_eq!(
            spelled(
                Path::new("/work/repo"),
                &["config", "--local", "core.hooksPath"]
            ),
            "git -C /work/repo config --local core.hooksPath"
        );
    }
}
