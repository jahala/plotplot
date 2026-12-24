//! A shell script as the commands it runs and the files it writes.
//!
//! This reads structure, never meaning: nothing is expanded or run. It knows which characters
//! end a command and which only sit in a quoted message, because a rule about one command has
//! to see all of that command and nothing of the next.
//!
//! The words inside quotes are still words of the command. A rule that looks for a flag finds
//! it wherever it stands, so `bash -c "git commit --no-verify"` cannot hide one.

use std::collections::VecDeque;

/// The operators a script is cut at, longest first, so `&>` is never read as `&` and `>`.
const OPERATORS: [&str; 19] = [
    "&>>", "<<<", "<<-", "&&", "||", ";;", "|&", "&>", ">>", ">|", ">&", "<<", "<&", "<>", ";",
    "|", "&", "<", ">",
];

/// The operators that end one command and begin the next. A line break is one too.
const SEPARATORS: [&str; 7] = [";", ";;", "|", "|&", "||", "&", "&&"];

/// The operators that open the word after them for writing.
const WRITING: [&str; 7] = [">", ">>", ">|", ">&", "&>", "&>>", "<>"];

#[derive(Clone, Debug, PartialEq, Eq)]
enum Token {
    /// One word, quotes and all.
    Word(String),
    /// `>`, `<<` and their kind, or a separator that sits inside quotes and separates nothing.
    Operator(&'static str),
    /// The end of a command.
    End,
}

/// What the characters being read are inside of.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Inside {
    Single,
    Double,
    Backtick,
    /// `$( … )`: its commands end inside it, and the command around it goes on after it.
    Substitution,
    /// `( … )`, whose commands stand on their own.
    Group,
}

/// A script, read once.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Script {
    tokens: Vec<Token>,
}

impl Script {
    pub fn read(text: &str) -> Script {
        let mut tokens = Vec::new();
        let mut waiting = VecDeque::from([text.to_owned()]);
        while let Some(text) = waiting.pop_front() {
            // A here-document's body is what a command reads, never part of its arguments, so
            // it is read as a script of its own: `bash <<EOF` runs it.
            waiting.extend(Reader::new(&text).read_into(&mut tokens));
            tokens.push(Token::End);
        }
        Script { tokens }
    }

    /// The words of each command, without its redirections.
    pub fn commands(&self) -> Vec<Vec<&str>> {
        self.tokens
            .split(|token| *token == Token::End)
            .map(|command| {
                let mut words = Vec::new();
                let mut redirected = false;
                for token in command {
                    match token {
                        Token::Word(_) if redirected => redirected = false,
                        Token::Word(word) => words.push(word.as_str()),
                        Token::Operator(operator) => redirected = !SEPARATORS.contains(operator),
                        Token::End => {}
                    }
                }
                words
            })
            .filter(|words| !words.is_empty())
            .collect()
    }

    /// The files the script writes through a redirection or `tee`.
    pub fn written(&self) -> Vec<String> {
        let mut paths = Vec::new();
        for pair in self.tokens.windows(2) {
            if let [Token::Operator(operator), Token::Word(target)] = pair
                && WRITING.contains(operator)
                && !(*operator == ">&" && is_descriptor(target))
            {
                paths.push(unquote(target).to_owned());
            }
        }
        for command in self.commands() {
            let mut words = command.iter().skip_while(|word| **word != "tee");
            if words.next().is_some() {
                paths.extend(
                    words
                        .filter(|word| !word.starts_with('-'))
                        .map(|word| unquote(word).to_owned()),
                );
            }
        }
        paths
    }
}

/// `>&2` and `>&-` name a descriptor; `>&out` names a file.
fn is_descriptor(word: &str) -> bool {
    word == "-" || word.chars().all(|c| c.is_ascii_digit())
}

/// A word with one layer of surrounding quotes removed, for a path written `"like this"`.
pub fn unquote(word: &str) -> &str {
    ['"', '\'']
        .into_iter()
        .find_map(|quote| word.strip_prefix(quote)?.strip_suffix(quote))
        .unwrap_or_else(|| word.trim_matches(['"', '\'']))
}

struct Heredoc {
    delimiter: String,
    strips_tabs: bool,
}

struct Reader {
    text: Vec<char>,
    at: usize,
    inside: Vec<Inside>,
    word: String,
    heredocs: Vec<Heredoc>,
    bodies: Vec<String>,
}

impl Reader {
    fn new(text: &str) -> Reader {
        Reader {
            text: text.chars().collect(),
            at: 0,
            inside: Vec::new(),
            word: String::new(),
            heredocs: Vec::new(),
            bodies: Vec::new(),
        }
    }

    /// Read to the end, and answer the here-document bodies met on the way.
    fn read_into(mut self, tokens: &mut Vec<Token>) -> Vec<String> {
        while let Some(&c) = self.text.get(self.at) {
            let next = self.text.get(self.at + 1).copied();
            let within = self.inside.last().copied();
            match c {
                '\\' if within != Some(Inside::Single) => match next {
                    // A line continued on the next one is one line.
                    Some('\n') => {
                        self.end_word(tokens);
                        self.at += 1;
                    }
                    Some(escaped) => {
                        self.word.extend([c, escaped]);
                        self.at += 1;
                    }
                    None => self.word.push(c),
                },
                '\'' if within != Some(Inside::Double) => self.toggle(Inside::Single, c),
                '"' if within != Some(Inside::Single) => self.toggle(Inside::Double, c),
                '`' if within != Some(Inside::Single) => self.toggle(Inside::Backtick, c),
                '$' if next == Some('(') && within != Some(Inside::Single) => {
                    self.word.push_str("$(");
                    self.inside.push(Inside::Substitution);
                    self.at += 1;
                }
                '(' if !self.quoted() => {
                    self.word.push(c);
                    self.inside.push(Inside::Group);
                }
                ')' if matches!(within, Some(Inside::Substitution | Inside::Group)) => {
                    self.word.push(c);
                    self.inside.pop();
                }
                '#' if self.word.is_empty() && !self.quoted() => {
                    // The line break after a comment still ends the command before it.
                    let left = self.text[self.at..].iter();
                    self.at += left.take_while(|c| **c != '\n').count();
                    continue;
                }
                '\n' => {
                    self.end_word(tokens);
                    self.at += 1;
                    self.take_heredocs();
                    if self.separates() {
                        tokens.push(Token::End);
                    }
                    continue;
                }
                _ if c.is_whitespace() => self.end_word(tokens),
                _ => match self.operator() {
                    Some(operator) => {
                        // `2>file`: the number is the descriptor, not an argument.
                        let descriptor = operator.starts_with(['<', '>'])
                            && !self.word.is_empty()
                            && is_descriptor(&self.word);
                        if descriptor {
                            self.word.clear();
                        }
                        self.end_word(tokens);
                        self.at += operator.len();
                        if SEPARATORS.contains(&operator) && self.separates() {
                            tokens.push(Token::End);
                        } else {
                            tokens.push(Token::Operator(operator));
                        }
                        if matches!(operator, "<<" | "<<-") && !self.quoted() {
                            self.note_heredoc(operator == "<<-");
                        }
                        continue;
                    }
                    None => self.word.push(c),
                },
            }
            self.at += 1;
        }
        self.end_word(tokens);
        self.bodies
    }

    fn end_word(&mut self, tokens: &mut Vec<Token>) {
        if !self.word.is_empty() {
            tokens.push(Token::Word(std::mem::take(&mut self.word)));
        }
    }

    fn toggle(&mut self, kind: Inside, c: char) {
        self.word.push(c);
        if self.inside.last() == Some(&kind) {
            self.inside.pop();
        } else {
            self.inside.push(kind);
        }
    }

    /// Whether the character being read is text in quotes.
    fn quoted(&self) -> bool {
        matches!(self.inside.last(), Some(Inside::Single | Inside::Double))
    }

    /// Whether a separator here ends the command being read. Inside quotes it is text, and
    /// inside a substitution it ends a command of the substitution's own.
    fn separates(&self) -> bool {
        self.inside.iter().all(|kind| *kind == Inside::Group)
    }

    fn operator(&self) -> Option<&'static str> {
        let rest = &self.text[self.at..];
        OPERATORS.into_iter().find(|operator| {
            operator
                .chars()
                .eq(rest.iter().copied().take(operator.len()))
        })
    }

    /// Remember the delimiter after a `<<`, whose body starts on the next line.
    fn note_heredoc(&mut self, strips_tabs: bool) {
        let delimiter: String = self.text[self.at..]
            .iter()
            .skip_while(|c| matches!(c, ' ' | '\t'))
            .take_while(|c| !c.is_whitespace() && !matches!(c, ';' | '|' | '&' | '<' | '>' | ')'))
            .filter(|c| !matches!(c, '"' | '\'' | '\\'))
            .collect();
        if !delimiter.is_empty() {
            self.heredocs.push(Heredoc {
                delimiter,
                strips_tabs,
            });
        }
    }

    /// Take the bodies waiting at the start of this line. One whose delimiter never comes was
    /// not a here-document, and its lines are read as the script they stand in.
    fn take_heredocs(&mut self) {
        for heredoc in std::mem::take(&mut self.heredocs) {
            if let Some((end, next)) = self.heredoc_end(&heredoc) {
                self.bodies.push(self.text[self.at..end].iter().collect());
                self.at = next;
            }
        }
    }

    /// Where a body starting here ends, and where the line after its delimiter begins.
    fn heredoc_end(&self, heredoc: &Heredoc) -> Option<(usize, usize)> {
        let mut start = self.at;
        for line in self.text[self.at..].split_inclusive(|c| *c == '\n') {
            let next = start + line.len();
            let text: String = line.iter().filter(|c| **c != '\n').collect();
            let text = if heredoc.strips_tabs {
                text.trim_start_matches('\t')
            } else {
                &text
            };
            if text == heredoc.delimiter {
                return Some((start, next));
            }
            start = next;
        }
        None
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn commands(text: &str) -> Vec<String> {
        Script::read(text)
            .commands()
            .iter()
            .map(|words| words.join(" "))
            .collect()
    }

    fn written(text: &str) -> Vec<String> {
        Script::read(text).written()
    }

    #[test]
    fn a_command_reads_as_tokens_with_its_operators_split_off() {
        assert_eq!(commands("echo x >.plotplot/bin/weeder"), ["echo x"]);
        assert_eq!(
            written("echo x >.plotplot/bin/weeder"),
            [".plotplot/bin/weeder"]
        );
        assert_eq!(commands("a && b || c ; d | e"), ["a", "b", "c", "d", "e"]);
        assert_eq!(commands("  "), Vec::<String>::new());
        assert_eq!(written("cat >> f"), ["f"]);
    }

    #[test]
    fn a_script_is_cut_where_a_command_ends() {
        assert_eq!(commands("a\nb & c"), ["a", "b", "c"]);
        assert_eq!(commands("a \\\n  -n"), ["a -n"], "a continued line is one");
        assert_eq!(commands("a # it's; b\nc"), ["a", "c"], "a comment is not");
        assert_eq!(commands("(a; b) && c"), ["(a", "b)", "c"]);
    }

    #[test]
    fn a_separator_in_quotes_or_a_substitution_ends_nothing_around_it() {
        for whole in [
            "git commit -m \"a; b | c\" -q",
            "git commit -m 'a && b\nc' -q",
            "git commit -m \"it's; done\" -q",
            "git commit -m \"say \\\"a; b\\\"\" -q",
            "git commit -m \"$(date; id)\" -q",
            "git commit -m `date; id` -q",
        ] {
            let read = commands(whole);
            assert_eq!(read.len(), 1, "{whole}: {read:?}");
            assert!(read[0].ends_with("-q"), "{whole}: {read:?}");
        }
    }

    #[test]
    fn a_here_document_is_read_apart_from_the_command_it_feeds() {
        assert_eq!(
            commands("git commit -m \"$(cat <<'EOF'\nuse head -n; ok\nEOF\n)\" -q"),
            ["git commit -m \"$(cat )\" -q", "use head -n", "ok"]
        );
        assert_eq!(
            commands("bash <<-END\n\trun this\n\tEND\nafter"),
            ["bash", "after", "run this"]
        );
        assert_eq!(
            commands("echo $((1 << 2))\nb"),
            ["echo $((1", "b"],
            "a shift is no here-document"
        );
    }

    #[test]
    fn every_way_of_writing_a_file_names_it() {
        for (text, paths) in [
            ("echo x >f", vec!["f"]),
            ("echo x >> f", vec!["f"]),
            ("echo x >| f", vec!["f"]),
            ("echo x &> f", vec!["f"]),
            ("echo x &>>f", vec!["f"]),
            ("echo x >& f", vec!["f"]),
            ("true;>f", vec!["f"]),
            ("cat 2> \"f\"", vec!["f"]),
            ("cat <> f", vec!["f"]),
            ("echo x | tee -a f g", vec!["f", "g"]),
            ("cat > f <<'EOF'\nbody\nEOF", vec!["f"]),
            ("cargo test 2>&1", vec![]),
            ("cat < f", vec![]),
            ("cat f", vec![]),
        ] {
            assert_eq!(written(text), paths, "{text}");
        }
    }

    #[test]
    fn a_redirection_is_no_argument() {
        assert_eq!(commands("cat f 2>&1 >out"), ["cat f"]);
    }
}
