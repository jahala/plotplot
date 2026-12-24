//! `plotplot status`: what waits for the owner.
//!
//! The questions are hedge's: it keeps the queue, takes the answers and decides whether a yes
//! holds (`docs/decisions/2026-11-05-gate-folds-into-hedge.md`). This face reads
//! `hedge list --json` and shows it, and never opens the queue's own files, so what counts as
//! waiting is written once. A queue that cannot be read is said to be unread: an owner who is
//! told nothing waits stops looking.

use std::ffi::OsStr;
use std::fmt::Write as _;
use std::io::Write;
use std::path::Path;
use std::process::{Command, Stdio};
use std::time::{Duration, Instant};

use serde::Deserialize;

use crate::error::one_line;
use crate::files;
use crate::process::{Ended, Ran, drain, reader, wait_until};

/// The program that keeps the owner's queue.
pub const HEDGE: &str = "hedge";

/// The exit code when the queue could not be read, the one `check` gives a gate that could
/// not run.
pub const UNREAD: i32 = 3;

/// How long hedge gets to list its queue, which is a folder of small files on this machine.
const TIMEOUT: Duration = Duration::from_secs(10);

/// How much of a digest names a request; `hedge answer` takes 8 to 64 characters of it.
const SHORT_DIGEST: usize = 12;

/// What `hedge list --json` answers, as far as this face shows it.
#[derive(Clone, Debug, PartialEq, Eq, Deserialize)]
pub struct Queue {
    /// How many requests wait, shown or not.
    pub open: usize,
    /// How many of them hedge left out of `shown`.
    pub more: usize,
    /// Answer files that do not carry the owner's signature.
    pub forged: Vec<Forged>,
    /// Requests whose use was recorded and whose record of it is gone.
    pub uses_missing: Vec<String>,
    /// What hedge said of each file it could not read.
    pub unreadable: Vec<String>,
    /// The first requests, ranked by hedge.
    pub shown: Vec<Request>,
}

/// An answer that does not count, and why.
#[derive(Clone, Debug, PartialEq, Eq, Deserialize)]
pub struct Forged {
    pub digest: String,
    pub why: String,
}

/// One question for the owner, in the fields of `contracts/request.md`.
#[derive(Clone, Debug, PartialEq, Eq, Deserialize)]
pub struct Request {
    pub digest: String,
    pub asker: String,
    pub ask: String,
    pub why: String,
    pub options: Vec<Choice>,
    /// Present when the owner may answer in their own words.
    pub other: Option<String>,
    pub expires_at: String,
}

/// One answer the owner may choose.
#[derive(Clone, Debug, PartialEq, Eq, Deserialize)]
pub struct Choice {
    pub id: String,
    pub label: String,
}

/// `plotplot status`. `search_path` is where hedge is looked for.
pub fn run_face(
    search_path: Option<&OsStr>,
    stdout: &mut dyn Write,
    stderr: &mut dyn Write,
) -> i32 {
    match read(search_path) {
        Ok(queue) => match write!(stdout, "{}", render(&queue)) {
            Ok(()) => 0,
            Err(_) => 1,
        },
        Err(why) => {
            let _ = writeln!(stderr, "what waits for you is not known: {}", shown(&why));
            UNREAD
        }
    }
}

/// hedge's queue, or the reason it could not be read.
fn read(search_path: Option<&OsStr>) -> std::result::Result<Queue, String> {
    let program = files::find_on_path(HEDGE, search_path)
        .ok_or_else(|| format!("{HEDGE} keeps the queue, and it is not on PATH"))?;
    parse(&list(&program)?)
}

/// `hedge list --json`, run to its end or to the timeout.
fn list(program: &Path) -> std::result::Result<Ran, String> {
    let mut child = Command::new(program)
        .args(["list", "--json"])
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .map_err(|error| format!("{}: {error}", program.display()))?;
    let (out, err) = (reader(child.stdout.take()), reader(child.stderr.take()));
    let deadline = Instant::now() + TIMEOUT;
    let code = match wait_until(&mut child, TIMEOUT) {
        Ended::Exited(code) => code.unwrap_or(1),
        Ended::TimedOut => {
            return Err(format!(
                "`{HEDGE} list --json` was still running after {} seconds",
                TIMEOUT.as_secs()
            ));
        }
        Ended::Failed(why) => return Err(format!("`{HEDGE} list --json`: {why}")),
    };
    Ok(Ran {
        code,
        stdout: drain(out, deadline),
        stderr: drain(err, deadline),
    })
}

/// The queue in what hedge answered.
fn parse(ran: &Ran) -> std::result::Result<Queue, String> {
    if ran.code != 0 {
        return Err(format!(
            "`{HEDGE} list --json` answered {}: {}",
            ran.code,
            ran.first_line().unwrap_or("it said nothing")
        ));
    }
    serde_json::from_str(&ran.stdout)
        .map_err(|error| format!("`{HEDGE} list --json` answered in a shape unknown here: {error}"))
}

/// The queue as the owner reads it: each question, then anything wrong with the queue itself.
pub fn render(queue: &Queue) -> String {
    let mut text = match queue.open {
        0 => "nothing waits for you\n".to_owned(),
        1 => "1 question waits for you\n".to_owned(),
        open => format!("{open} questions wait for you\n"),
    };
    for request in &queue.shown {
        question(&mut text, request);
    }
    if queue.more > 0 {
        let _ = writeln!(text, "\n{} more, shown once these are answered", queue.more);
    }

    let wrong: Vec<String> = queue
        .forged
        .iter()
        .map(|it| {
            format!(
                "the answer to {} does not count: {}",
                short(&it.digest),
                shown(&it.why)
            )
        })
        .chain(queue.uses_missing.iter().map(|digest| {
            format!(
                "the yes to {} was used, and the record of its use is gone",
                short(digest)
            )
        }))
        .chain(
            queue
                .unreadable
                .iter()
                .map(|what| format!("unreadable: {}", shown(what))),
        )
        .collect();
    if !wrong.is_empty() {
        text.push_str("\nsomething is wrong in the queue\n");
        for line in wrong {
            let _ = writeln!(text, "  {line}");
        }
    }
    text
}

/// One question: what is asked, by whom and why, the answers, and how to give one.
fn question(text: &mut String, request: &Request) {
    let _ = writeln!(text, "\n{}", shown(&request.ask));
    let _ = writeln!(
        text,
        "  {} asks: {}",
        shown(&request.asker),
        shown(&request.why)
    );
    for option in &request.options {
        let _ = writeln!(text, "  {}: {}", shown(&option.id), shown(&option.label));
    }
    let _ = writeln!(
        text,
        "  silence answers no at {}",
        shown(&request.expires_at)
    );
    let mut answers: Vec<String> = request.options.iter().map(|it| shown(&it.id)).collect();
    answers.push("no".to_owned());
    let own_words = match request.other {
        Some(_) => ", or --other \"<your words>\"",
        None => "",
    };
    let _ = writeln!(
        text,
        "  to answer: {HEDGE} answer {} <{}>{own_words}",
        short(&request.digest),
        answers.join("|")
    );
}

/// Enough of a digest to name its request.
fn short(digest: &str) -> String {
    shown(digest).chars().take(SHORT_DIGEST).collect()
}

/// An asker's text, on one line and with nothing a terminal would act on: any program can put
/// a question in the queue, and an escape sequence in it could redraw what the owner reads.
fn shown(text: &str) -> String {
    let safe: String = text
        .chars()
        .map(|c| if c.is_control() { ' ' } else { c })
        .collect();
    one_line(&safe)
}

#[cfg(test)]
mod tests {
    use super::*;

    const DIGEST: &str = "1a2b3c4d5e6f708192a3b4c5d6e7f8091a2b3c4d5e6f708192a3b4c5d6e7f809";

    fn request() -> Request {
        Request {
            digest: DIGEST.to_owned(),
            asker: "pleach".to_owned(),
            ask: "Publish the release?".to_owned(),
            why: "every check passed".to_owned(),
            options: vec![Choice {
                id: "yes".to_owned(),
                label: "Publish it".to_owned(),
            }],
            other: None,
            expires_at: "2026-12-25T10:00:00Z".to_owned(),
        }
    }

    fn queue(shown: Vec<Request>) -> Queue {
        Queue {
            open: shown.len(),
            more: 0,
            forged: Vec::new(),
            uses_missing: Vec::new(),
            unreadable: Vec::new(),
            shown,
        }
    }

    #[test]
    fn a_question_carries_its_asker_its_deadline_and_the_command_that_answers_it() {
        assert_eq!(
            render(&queue(vec![request()])),
            "1 question waits for you\n\
             \n\
             Publish the release?\n\
             \x20 pleach asks: every check passed\n\
             \x20 yes: Publish it\n\
             \x20 silence answers no at 2026-12-25T10:00:00Z\n\
             \x20 to answer: hedge answer 1a2b3c4d5e6f <yes|no>\n"
        );
    }

    #[test]
    fn an_empty_queue_says_nothing_waits() {
        assert_eq!(render(&queue(Vec::new())), "nothing waits for you\n");
    }

    #[test]
    fn a_question_open_to_the_owners_words_says_how_to_give_them() {
        let open = Request {
            other: Some("they steer the next draft".to_owned()),
            ..request()
        };
        let text = render(&queue(vec![open]));
        assert!(
            text.ends_with("<yes|no>, or --other \"<your words>\"\n"),
            "{text}"
        );
    }

    #[test]
    fn the_questions_hedge_left_out_are_counted() {
        let queue = Queue {
            open: 7,
            more: 6,
            ..queue(vec![request()])
        };
        let text = render(&queue);
        assert!(text.starts_with("7 questions wait for you\n"), "{text}");
        assert!(
            text.ends_with("\n6 more, shown once these are answered\n"),
            "{text}"
        );
    }

    #[test]
    fn a_queue_somebody_tampered_with_says_so_even_when_nothing_waits() {
        let queue = Queue {
            forged: vec![Forged {
                digest: DIGEST.to_owned(),
                why: "no key signed it".to_owned(),
            }],
            uses_missing: vec![DIGEST.to_owned()],
            unreadable: vec!["requests/x.json: not JSON".to_owned()],
            ..queue(Vec::new())
        };
        assert_eq!(
            render(&queue),
            "nothing waits for you\n\
             \n\
             something is wrong in the queue\n\
             \x20 the answer to 1a2b3c4d5e6f does not count: no key signed it\n\
             \x20 the yes to 1a2b3c4d5e6f was used, and the record of its use is gone\n\
             \x20 unreadable: requests/x.json: not JSON\n"
        );
    }

    #[test]
    fn an_askers_text_cannot_draw_on_the_terminal_or_add_a_line() {
        let hostile = Request {
            ask: "Publish?\u{1b}[2K\r\nnothing waits for you".to_owned(),
            ..request()
        };
        let text = render(&queue(vec![hostile]));
        assert!(!text.contains('\u{1b}') && !text.contains('\r'), "{text:?}");
        assert!(
            text.contains("\nPublish? [2K nothing waits for you\n"),
            "{text:?}"
        );
    }

    #[test]
    fn an_answer_in_another_shape_is_a_reason_and_never_an_empty_queue() {
        let ran = Ran {
            code: 0,
            stdout: "{\"ok\":true}".to_owned(),
            stderr: String::new(),
        };
        let why = parse(&ran).expect_err("no queue in it");
        assert!(why.contains("shape unknown here"), "{why}");
    }

    #[test]
    fn a_refusal_carries_hedges_own_words() {
        let ran = Ran {
            code: 2,
            stdout: String::new(),
            stderr: "the queue's folder is not yours\n".to_owned(),
        };
        assert_eq!(
            parse(&ran),
            Err("`hedge list --json` answered 2: the queue's folder is not yours".to_owned())
        );
    }
}
