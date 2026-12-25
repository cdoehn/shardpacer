//! Extract a location and the first compiler error. Ignore source excerpts,
//! stack frames and warnings. Keep paths relative to a single file name.
use super::{Deserialize, Serialize};

fn filename(name: &str) -> bool {
    name.len() <= 160
        && name.contains('.')
        && name
            .chars()
            .all(|c| c.is_alphanumeric() || "_.-+ ".contains(c))
}

#[derive(Serialize, Deserialize)]
pub(super) struct Error {
    file: String,
    line: u32,
    message: String,
}

fn message(raw: &str) -> String {
    let value = raw.trim();
    let lower = value.to_ascii_lowercase();
    let sensitive = [
        "token",
        "password",
        "secret",
        "authorization",
        "api_key",
        "api-key",
        "apikey",
        "passphrase",
        "passwd",
        "access_key",
        "cookie",
        "signature=",
        "basic ",
        "credential",
        "bearer ",
        "private key",
        "://",
        "?",
        "@",
    ];
    if value.is_empty()
        || value.chars().any(char::is_control)
        || sensitive.iter().any(|needle| lower.contains(needle))
    {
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
        let kotlin = line.strip_prefix("e: ");
        let line = kotlin.unwrap_or(line);
        let mut fields = line.strip_prefix("file://").unwrap_or(line).splitn(3, ':');
        let file = fields.next()?;
        let raw_number = fields.next()?.trim();
        let number = if kotlin.is_some() && raw_number.starts_with('(') {
            raw_number.trim_start_matches('(').split_once(',')?.0
        } else {
            raw_number
        };
        let tail = fields.next()?.trim_start();
        let body = tail
            .trim_start_matches(|c: char| c.is_ascii_digit())
            .trim_start_matches(':')
            .trim_start();
        let reason = if kotlin.is_some() {
            body
        } else {
            body.strip_prefix("error: ")
                .or_else(|| body.strip_prefix("fatal error: "))
                .or_else(|| body.strip_prefix("Error: "))?
        };
        Error::new(file, number, reason)
    }
}
