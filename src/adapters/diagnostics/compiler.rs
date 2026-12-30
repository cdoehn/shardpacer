//! Identify the first compiler error or promoted warning. Ignore source
//! excerpts and stack frames. Keep only the file name from a source path.
use super::{Deserialize, Serialize};

fn filename(name: &str) -> bool {
    name.len() <= 160
        && name.contains('.')
        && name
            .chars()
            .all(|c| c.is_alphanumeric() || "_.-+ ".contains(c))
}

#[derive(Serialize, Deserialize, PartialEq, Eq)]
pub(super) struct Error {
    file: String,
    line: u32,
    message: String,
}

fn message(raw: &str) -> String {
    let value = raw.trim();
    if value.is_empty() || super::sensitive(value) {
        return "compiler error (details withheld)".into();
    }
    value.chars().take(180).collect()
}
impl Error {
    fn new(file: &str, line: &str, reason: &str) -> Option<Self> {
        let file = file.rsplit('/').next()?;
        let line = line.parse::<u32>().ok()?;
        if !filename(file) || line == 0 {
            return None;
        }
        Some(Self {
            file: file.into(),
            line,
            message: message(reason),
        })
    }
    pub(super) fn display(&self) -> Option<String> {
        (filename(&self.file) && self.line > 0)
            .then(|| format!("{}:{} · {}", self.file, self.line, message(&self.message)))
    }
}

#[derive(Default)]
pub(super) struct Parser {
    rust: Option<String>,
}
impl Parser {
    pub(super) fn line(&mut self, raw: &str) -> Option<Error> {
        let line = raw.trim();
        if let Some(reason) = self.rust.take()
            && let Some(place) = line.strip_prefix("--> ")
        {
            let mut fields = place.split(':');
            return Error::new(fields.next()?, fields.next()?, &reason);
        }
        if line.starts_with("error[") || line.starts_with("error: ") {
            self.rust = Some(message(line.split_once(": ")?.1));
            return None;
        }
        location(line, Level::Error)
    }
}

enum Level {
    Warning,
    Error,
}

// Java, GCC, Clang and Dart put the severity after the source position.
// Kotlin puts it before the file name and has two formats for the column.
fn location(line: &str, level: Level) -> Option<Error> {
    let kotlin = line.strip_prefix(match level {
        Level::Warning => "w: ",
        Level::Error => "e: ",
    });
    let line = kotlin.unwrap_or(line);
    let mut fields = line.strip_prefix("file://").unwrap_or(line).splitn(3, ':');
    let file = fields.next()?;
    let mut number = fields.next()?.trim();
    if kotlin.is_some()
        && let Some(place) = number.strip_prefix('(')
    {
        number = place.split_once(',')?.0;
    }
    let body = fields.next()?.trim_start();
    let body = body
        .trim_start_matches(|c: char| c.is_ascii_digit())
        .trim_start_matches(':')
        .trim_start();
    let reason = match level {
        _ if kotlin.is_some() => body,
        Level::Warning => body.strip_prefix("warning: ")?,
        Level::Error => body
            .strip_prefix("error: ")
            .or_else(|| body.strip_prefix("fatal error: "))
            .or_else(|| body.strip_prefix("Error: "))?,
    };
    Error::new(file, number, reason)
}

/// Compiler warnings are evidence only when the compiler explicitly
/// promotes them. Do not mix tasks or infer ordering across output streams.
#[derive(Serialize, Deserialize)]
pub(super) struct Promotion {
    warning: Option<Error>,
    werror: bool,
}

impl Promotion {
    pub(super) fn includes(&self, error: &Error) -> bool {
        self.warning.as_ref() == Some(error)
    }
    pub(super) fn display(&self) -> String {
        let mut text = "Warning treated as an error".to_owned();
        if self.werror {
            text.push_str(" (-Werror)");
        }
        if let Some(place) = self.warning.as_ref().and_then(Error::display) {
            text.push_str(&format!(" · {place}"));
        }
        text
    }
}

#[derive(Default)]
pub(super) struct Warnings {
    current: Option<String>,
    first: Option<Error>,
}
impl Warnings {
    pub(super) fn line(&mut self, line: &str) -> Option<(Promotion, Option<String>)> {
        if let Some(rest) = line.strip_prefix("Task ") {
            let name = rest.split_whitespace().next().filter(|v| super::task(v));
            if self.current.as_deref() != name || name.is_none() {
                self.first = None;
                self.current = name.map(str::to_owned);
            }
            return None;
        }
        let line = line.trim();
        if self.first.is_none() {
            self.first = location(line, Level::Warning);
        }
        let direct = line
            .strip_suffix(']')
            .and_then(|s| s.rsplit_once(" [-Werror"))
            .is_some_and(|(_, flag)| {
                flag.is_empty()
                    || (flag.starts_with(['=', ','])
                        && flag.len() > 1
                        && flag[1..]
                            .bytes()
                            .all(|c| c.is_ascii_alphanumeric() || b"-_+".contains(&c)))
            });
        let warning = if direct {
            location(line, Level::Error)?
        } else {
            let werror = matches!(
                line,
                "error: warnings found and -Werror specified"
                    | "e: warnings found and -Werror specified"
            );
            if !werror
                && !matches!(
                    line,
                    "cc1: all warnings being treated as errors"
                        | "cc1plus: all warnings being treated as errors"
                )
            {
                return None;
            }
            return Some((
                Promotion {
                    warning: self.first.take(),
                    werror,
                },
                self.current.clone(),
            ));
        };
        Some((
            Promotion {
                warning: Some(warning),
                werror: true,
            },
            self.current.clone(),
        ))
    }
}
