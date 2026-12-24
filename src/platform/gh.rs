//! GitHub's API, reached through `gh` behind one trait, so everything around a call can be
//! judged without a network.

use std::io::Write as _;
use std::path::PathBuf;
use std::process::{Command, Stdio};

use crate::process::Ran;

/// The program the platform is reached through.
pub const GH: &str = "gh";

/// One call to GitHub's API. The real implementation runs `gh`; a test double answers from
/// canned JSON so everything around the call can be judged without a network.
pub trait Gh {
    /// The method, the path under the API root, and the JSON body when there is one.
    fn api(&self, method: &str, path: &str, body: Option<&str>) -> Ran;
    /// A read of a file's raw contents: GitHub answers the file's bytes, not JSON about it.
    fn raw(&self, path: &str) -> Ran;
}

/// The Accept header that makes GitHub's contents endpoint answer a file's bytes rather than
/// JSON carrying them in base64.
pub const RAW: &str = "Accept: application/vnd.github.raw+json";

/// The real `gh`: the executable found on the search path, one process per call, with the
/// planter's own login.
pub struct GhCli {
    pub program: PathBuf,
}

impl Gh for GhCli {
    fn api(&self, method: &str, path: &str, body: Option<&str>) -> Ran {
        self.run(
            &call_args(method, path, body.is_some()),
            body,
            &call_line(method, path),
        )
    }

    fn raw(&self, path: &str) -> Ran {
        self.run(&raw_args(path), None, &raw_line(path))
    }
}

impl GhCli {
    /// One gh process: its arguments, the body on stdin when there is one, and the line that
    /// names the call when gh could not be run at all.
    fn run(&self, args: &[String], body: Option<&str>, line: &str) -> Ran {
        let failed = |error: std::io::Error| Ran {
            code: 1,
            stdout: String::new(),
            stderr: format!("{line}: {error}\n"),
        };
        let mut child = match Command::new(&self.program)
            .args(args)
            .stdin(if body.is_some() {
                Stdio::piped()
            } else {
                Stdio::null()
            })
            .stdout(Stdio::piped())
            .stderr(Stdio::piped())
            .spawn()
        {
            Ok(child) => child,
            Err(error) => return failed(error),
        };

        // The body goes in whole and the pipe closes when `stdin` drops, which is how gh
        // knows the input has ended.
        let written = match (body, child.stdin.take()) {
            (Some(body), Some(mut stdin)) => stdin.write_all(body.as_bytes()),
            _ => Ok(()),
        };
        let ran = match child.wait_with_output() {
            Ok(output) => Ran {
                code: output.status.code().unwrap_or(1),
                stdout: String::from_utf8_lossy(&output.stdout).into_owned(),
                stderr: String::from_utf8_lossy(&output.stderr).into_owned(),
            },
            Err(error) => return failed(error),
        };
        // A gh that failed has said why in its own words; one that succeeded without the
        // whole body cannot have applied it, and that is said instead.
        match written {
            Err(error) if ran.code == 0 => failed(error),
            _ => ran,
        }
    }
}

/// gh's arguments for one call: `api <path>` for a read, `api -X <METHOD> <path> --input -`
/// for a call carrying a body on stdin.
pub fn call_args(method: &str, path: &str, has_body: bool) -> Vec<String> {
    let mut args = vec!["api".to_owned()];
    if method != "GET" || has_body {
        args.extend(["-X".to_owned(), method.to_owned()]);
    }
    args.push(path.to_owned());
    if has_body {
        args.extend(["--input".to_owned(), "-".to_owned()]);
    }
    args
}

/// The call as a planter would type it, which is the line that names a failure.
pub fn call_line(method: &str, path: &str) -> String {
    if method == "GET" {
        format!("{GH} api {path}")
    } else {
        format!("{GH} api -X {method} {path}")
    }
}

/// gh's arguments for a raw read: `api -H "<RAW>" <path>`, a GET.
pub fn raw_args(path: &str) -> Vec<String> {
    vec![
        "api".to_owned(),
        "-H".to_owned(),
        RAW.to_owned(),
        path.to_owned(),
    ]
}

/// A raw read as a planter would type it.
pub fn raw_line(path: &str) -> String {
    format!("{GH} api -H \"{RAW}\" {path}")
}

/// A `gh` that answers from canned JSON per method and path and remembers every call in
/// order. It stands in for GitHub alone: the body, the comparison, the region and the
/// read-back it feeds are the real functions.
#[cfg(test)]
pub(crate) mod recorded {
    use std::cell::RefCell;
    use std::collections::BTreeMap;

    use super::{Gh, Ran};

    /// One call as the double saw it: method, path, and the body on stdin when there was one.
    /// A read of raw file contents is recorded, and answered, under the method `RAW`.
    pub type Call = (String, String, Option<String>);

    /// The method a raw read is recorded under: a read, never a write.
    pub const RAW_READ: &str = "RAW";

    #[derive(Default)]
    pub struct Recorded {
        answers: BTreeMap<(String, String), Ran>,
        calls: RefCell<Vec<Call>>,
    }

    impl Recorded {
        /// A successful answer carrying `json` on stdout.
        pub fn answer(mut self, method: &str, path: &str, json: &str) -> Recorded {
            self.answers.insert(
                (method.to_owned(), path.to_owned()),
                Ran {
                    code: 0,
                    stdout: json.to_owned(),
                    stderr: String::new(),
                },
            );
            self
        }

        /// A successful raw read carrying the file's `text` on stdout.
        pub fn raw_answer(self, path: &str, text: &str) -> Recorded {
            self.answer(RAW_READ, path, text)
        }

        /// An answer exactly as gh gave it, failure included.
        pub fn ran(mut self, method: &str, path: &str, ran: Ran) -> Recorded {
            self.answers
                .insert((method.to_owned(), path.to_owned()), ran);
            self
        }

        pub fn calls(&self) -> Vec<Call> {
            self.calls.borrow().clone()
        }

        /// The calls that would change something on the platform.
        pub fn writes(&self) -> Vec<Call> {
            self.calls()
                .into_iter()
                .filter(|(method, _, _)| method != "GET" && method != RAW_READ)
                .collect()
        }

        fn call(&self, method: &str, path: &str, body: Option<&str>) -> Ran {
            self.calls.borrow_mut().push((
                method.to_owned(),
                path.to_owned(),
                body.map(str::to_owned),
            ));
            self.answers
                .get(&(method.to_owned(), path.to_owned()))
                .cloned()
                .unwrap_or_else(|| Ran {
                    code: 1,
                    stdout: String::new(),
                    stderr: format!("the double holds no answer for {method} {path}\n"),
                })
        }
    }

    impl Gh for Recorded {
        fn api(&self, method: &str, path: &str, body: Option<&str>) -> Ran {
            self.call(method, path, body)
        }

        fn raw(&self, path: &str) -> Ran {
            self.call(RAW_READ, path, None)
        }
    }
}
