use super::*;
use crate::presentation::nanos;
use Column::*;
use ratatui::{
    style::Modifier,
    text::{Line, Span},
};
use shardpacer::monitor::{Column, Filters, PytestCounts, TestRow, TestWindow};

#[derive(Default, Clone, Copy)]
enum Mode {
    Total,
    Phases,
    #[default]
    Both,
}

enum Prompt {
    Name,
    Status,
    Runner,
    Minimum,
}
impl Prompt {
    fn label(&self) -> &'static str {
        match self {
            Self::Name => "Name",
            Self::Status => "Status",
            Self::Runner => "Runner",
            Self::Minimum => "Minimum duration (seconds)",
        }
    }
}
#[derive(Default)]
pub(super) struct TestList {
    filters: Filters,
    order: Column,
    ascending: bool,
    mode: Mode,
    pub menu: Option<usize>,
    input: Option<(Prompt, String)>,
    pub width: usize,
}

fn duration(s: &str) -> Option<u64> {
    let (a, b) = s.split_once('.').unwrap_or((s, ""));
    if b.len() > 9
        || !b.bytes().all(|c| c.is_ascii_digit())
        || !a.bytes().all(|c| c.is_ascii_digit())
        || a.is_empty() && b.is_empty()
    {
        return None;
    }
    let whole = if a.is_empty() {
        0
    } else {
        a.parse::<u64>().ok()?
    };
    whole
        .checked_mul(1_000_000_000)?
        .checked_add(format!("{b:0<9}").parse().ok()?)
}

impl TestList {
    pub fn query(&self, batch: &str, pos: &navigation::Cursor, rows: usize) -> TestQuery {
        TestQuery {
            batch: batch
                .to_owned()
                .try_into()
                .expect("displayed batch identifier"),
            column: self.order,
            ascending: self.ascending,
            filters: self.filters.clone(),
            offset: pos.first,
            limit: rows.clamp(1, 256) as u16,
            anchor: pos.id.clone(),
            inspect: pos.detail,
        }
    }
    fn sort(&mut self, c: Column) {
        self.ascending = if self.order == c {
            !self.ascending
        } else {
            matches!(c, Test | Status | Runner | Worker)
        };
        self.order = c;
        self.menu = None;
    }
    pub fn close(&mut self) {
        self.menu = None;
        self.input = None;
    }
    pub fn editing(&self) -> bool {
        self.input.is_some()
    }
    pub fn key(&mut self, k: KeyCode, message: &mut Option<(Role, String)>) -> bool {
        if let Some((prompt, text)) = &mut self.input {
            match k {
                KeyCode::Esc => self.input = None,
                KeyCode::Backspace => {
                    text.pop();
                }
                KeyCode::Char(c)
                    if text.len() + c.len_utf8()
                        <= (if matches!(prompt, Prompt::Name) {
                            1024
                        } else {
                            256
                        })
                        && !c.is_control() =>
                {
                    text.push(c)
                }
                KeyCode::Enter => {
                    match prompt {
                        Prompt::Name => self.filters.text = text.clone(),
                        Prompt::Runner => self.filters.runner = text.trim().to_owned(),
                        Prompt::Status => self.filters.status = text.trim().to_owned(),
                        Prompt::Minimum if text.is_empty() => self.filters.minimum_ns = None,
                        Prompt::Minimum => match duration(text.trim()) {
                            Some(v) => self.filters.minimum_ns = Some(v),
                            None => {
                                *message = Some((Role::Error, "Enter seconds, e.g. 0.125".into()));
                                return true;
                            }
                        },
                    }
                    self.input = None;
                }
                _ => {}
            }
            return true;
        }
        if let Some(i) = self.menu {
            let n = Column::ALL.len();
            match k {
                KeyCode::Left | KeyCode::Up => self.menu = Some((i + n - 1) % n),
                KeyCode::Right | KeyCode::Down => self.menu = Some((i + 1) % n),
                KeyCode::Esc => self.menu = None,
                KeyCode::Enter => self.sort(Column::ALL[i]),
                _ => return false,
            }
            return true;
        }
        match k {
            KeyCode::Char('s') => self.menu = Some(self.order as usize),
            KeyCode::Char('v') => {
                self.mode = match self.mode {
                    Mode::Both => Mode::Total,
                    Mode::Total => Mode::Phases,
                    Mode::Phases => Mode::Both,
                }
            }
            KeyCode::Char('/') => self.input = Some((Prompt::Name, self.filters.text.clone())),
            KeyCode::Char('u') => self.input = Some((Prompt::Runner, self.filters.runner.clone())),
            KeyCode::Char('f') => self.input = Some((Prompt::Status, self.filters.status.clone())),
            KeyCode::Char('m') => self.input = Some((Prompt::Minimum, String::new())),
            KeyCode::Char('1') => self.filters.status = "Running".into(),
            KeyCode::Char('2') => self.filters.status = "Failed".into(),
            KeyCode::Char('0') => self.filters = Filters::default(),
            _ => return false,
        }
        true
    }
    pub fn command(&self, t: Theme, help: bool) -> Line<'static> {
        if let Some((p, s)) = &self.input {
            return Line::from(vec![
                Span::styled(format!(" {}  ", p.label()), t.style(Role::Text)),
                Span::styled(format!("{s}_"), t.style(Role::Key)),
                Span::styled("   Enter Apply   Esc Cancel", t.style(Role::Muted)),
            ]);
        }
        if let Some(i) = self.menu {
            let col = Column::ALL[i];
            let arrow = if self.order == col { self.arrow() } else { "" };
            return Line::from(vec![
                Span::styled(" Sort  ← ", t.style(Role::Key)),
                Span::styled(
                    format!("› {col:?}{arrow}  "),
                    t.row(true).fg(t.color(Role::Key)),
                ),
                Span::styled(
                    format!(
                        " →  {} / {}   Enter Apply   Esc Back",
                        i + 1,
                        Column::ALL.len()
                    ),
                    t.style(Role::Muted),
                ),
            ]);
        }
        let keys = if help {
            " f Status   u Runner   m Minimum   v Columns   x Raw   l Light/dark   q Quit"
        } else {
            " / Search  s Sort  1 Running  2 Failed  0 All  v Columns  Enter Details  ? Help"
        };
        let mut line = Line::default();
        for (i, s) in keys.split(' ').filter(|s| !s.is_empty()).enumerate() {
            line.push_span(Span::styled(
                if i % 2 == 0 {
                    format!(" {s} ")
                } else {
                    format!("{s} ")
                },
                t.style(if i % 2 == 0 { Role::Key } else { Role::Muted }),
            ));
        }
        line
    }
    fn arrow(&self) -> &'static str {
        if self.ascending { "↑" } else { "↓" }
    }

    pub fn legend(&self, p: &TestWindow) -> String {
        let f = &self.filters;
        let mut parts = vec![format!("{:?}{}", self.order, self.arrow())];
        if !f.text.is_empty() {
            parts.push(format!("Name {}", f.text));
        }
        if !f.status.is_empty() {
            parts.push(format!("Status {}", f.status));
        }
        if !f.runner.is_empty() {
            parts.push(format!("Runner {}", f.runner));
        }
        if let Some(n) = f.minimum_ns {
            parts.push(format!("Min {}", nanos(n)));
        }
        parts.push(format!(
            "Exact {}  Reused {}  Total {}",
            p.exact, p.reused, p.total
        ));
        parts.join("  ")
    }

    fn columns(&self) -> Vec<(Column, usize)> {
        let w = self.width;
        let wide = w >= 140;
        let phases = matches!(self.mode, Mode::Phases) || (wide && matches!(self.mode, Mode::Both));
        let mut cols = vec![(Status, 15), (Test, 0)];
        if w >= 72 && (!phases || w >= 95) {
            cols.extend([(Runner, if wide { 15 } else { 10 }), (Worker, 10)]);
        }
        if !matches!(self.mode, Mode::Phases) {
            cols.push((Total, 10));
        }
        if w >= 54 {
            cols.push((Elapsed, 11));
        }
        if phases {
            cols.extend([(Setup, 10), (Call, 10), (Teardown, 10)]);
        }
        if wide {
            cols.extend([(Start, 8), (End, 8)]);
        }
        let fixed: usize = cols.iter().map(|(_, n)| n + 2).sum();
        cols[1].1 = w.saturating_sub(fixed).max(5);
        cols
    }
    pub fn click(&mut self, x: usize) {
        let mut left = 2;
        for (col, width) in self.columns() {
            if (left..left + width).contains(&x) {
                self.sort(col);
                break;
            }
            left += width + 2;
        }
    }

    pub fn lines(&self, t: Theme, row: Option<&TestRow>, selected: bool) -> Line<'static> {
        let mut out = Line::from(if selected { "› " } else { "  " });
        for (col, width) in self.columns() {
            let (value, role) = if let Some(row) = row {
                cell(row, col)
            } else if col == self.order {
                (format!("{col:?}{}", self.arrow()), Role::Key)
            } else {
                (format!("{col:?}"), Role::Text)
            };
            let value = views::compact(&value, width);
            let pad = " ".repeat(width.saturating_sub(Span::raw(&value).width()));
            let field = if matches!(col, Status | Test | Runner | Worker) {
                format!("{value}{pad}  ")
            } else {
                format!("{pad}{value}  ")
            };
            let mut style = t.style(role);
            if col == self.order && row.is_none() {
                style = style.add_modifier(Modifier::BOLD);
            }
            out.push_span(Span::styled(field, style));
        }
        out
    }
}

fn cell(row: &TestRow, c: Column) -> (String, Role) {
    let role = Role::status(&row.status.to_ascii_lowercase());
    let value = match c {
        Test => Some(row.selector.clone()),
        Status => Some(role.label(&row.status)),
        Runner => row.runner.clone(),
        Worker => row.worker.clone(),
        Total => row
            .total
            .map(|n| format!("{}{}", if row.partial { "~" } else { "" }, nanos(n))),
        Elapsed => row.elapsed.map(|n| {
            format!(
                "{}{}",
                if row.status == "Running" { "≥" } else { "" },
                nanos(n)
            )
        }),
        Setup => row.phases[0].map(nanos),
        Call => row.phases[1].map(nanos),
        Teardown => row.phases[2].map(nanos),
        Start => row.start.map(clock),
        End => row.end.map(clock),
    };
    let style = match c {
        _ if value.is_none() => Role::Muted,
        Status => role,
        Total if row.partial => Role::Warning,
        Elapsed if row.status == "Running" => Role::Active,
        Start | End => Role::Muted,
        _ => Role::Text,
    };
    (value.unwrap_or_else(|| "—".into()), style)
}
fn clock(ns: u64) -> String {
    let date = local_date_time(ns / 1_000_000);
    date.rsplit(' ').next().unwrap_or("—").to_owned()
}

pub(super) fn counts(n: &PytestCounts) -> String {
    format!(
        "Pytest starts {}  Retries {}  Avoided {}  Bundles {} / {} tests  Discovery {}  Required {}  Single session {}",
        n.invocations,
        n.retries,
        n.avoided,
        n.automatic,
        n.bundled_members,
        n.discoveries,
        n.required,
        n.single_session
    )
}
pub(super) fn details(p: &TestWindow, r: &TestRow, raw: bool) -> Vec<String> {
    let Some(info) = p.info.as_ref().filter(|i| i.test.selector == r.selector) else {
        return vec!["Loading details".into()];
    };
    if raw {
        return details::raw(info);
    }
    let mut lines = details::test_lines(&info.test);
    if !info.test.attempts.is_empty() {
        lines.push("Use batch attempts for the complete attempt history".into());
    }
    lines.push(format!("Test ID      {}", r.id));
    lines.push(format!("Group        {}", info.group));
    lines.push(format!("Status       {}", cell(r, Status).0));
    lines.push(format!("Elapsed      {}", cell(r, Elapsed).0));
    lines.push(format!("Missing      {}", info.missing.join(", ")));
    lines.push(format!("Unresolved   {}", info.unresolved.join(", ")));
    let mut prediction = None;
    for m in &info.measurements {
        lines.push(format!(
            "{} on {}  {}",
            if m.exact { "Exact" } else { "Reused" },
            m.runner,
            nanos(m.nanos)
        ));
        if r.runner.as_ref() == Some(&m.runner) {
            prediction = Some(m.nanos);
        }
    }
    lines.push(format!(
        "Estimate     {}",
        prediction.map_or_else(|| "—".into(), nanos)
    ));
    for ev in &info.evidence {
        let full =
            |n: Option<u64>| n.map_or_else(|| "—".into(), |ns| local_date_time(ns / 1_000_000));
        lines.push(format!("Attempt      {}", ev.attempt));
        lines.push(format!(
            "Start {}  End {}",
            full(ev.times.start),
            full(ev.times.end)
        ));
        for col in [Total, Setup, Call, Teardown, Elapsed] {
            lines.push(format!("{col:?}  {}", cell(&ev.times, col).0));
        }
        if ev.times.partial {
            lines.push("~ Partial measurement".into());
        }
        if let Some(reason) = &ev.reason {
            lines.extend(reason.lines().map(|s| format!("Reason       {s}")));
        }
        for e in &ev.errors {
            lines.extend(e.lines().map(|s| format!("× {s}")));
        }
        for a in &ev.artifacts {
            lines.push(format!("Artifact  {a}"));
        }
    }
    for w in &p.workers {
        lines.push(format!(
            "{} / {}  Bundle {} / {}",
            w.runner, w.worker, w.position, w.size
        ));
    }
    lines
}
