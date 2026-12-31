use super::*;
use Role::*;
use ratatui::{
    layout::Rect,
    style::Modifier,
    text::{Line, Span},
    widgets::Paragraph,
};

pub(super) const TOP: u16 = 4;
pub(super) const BRAND: &str = " ShardPacer ";
pub(super) const FOOT: u16 = 3;

fn strip(frame: &mut Frame, y: u16, text: Line<'_>) {
    if y < frame.area().height {
        frame.render_widget(text, Rect::new(0, y, frame.area().width, 1));
    }
}

pub(super) fn compact(s: &str, n: usize) -> String {
    let line = Line::from(s);
    if line.width() <= n {
        return s.to_owned();
    }
    let mut part = String::new();
    let mut cells = 1;
    for g in line.styled_graphemes(ratatui::style::Style::default()) {
        cells += Span::raw(g.symbol).width();
        if cells > n {
            break;
        }
        part.push_str(g.symbol);
    }
    part.push('…');
    part
}

impl Screen {
    fn header(&self, frame: &mut Frame, v: &Status) {
        let w = frame.area().width;
        let theme = self.theme;
        let mut line = Line::from(Span::styled(
            BRAND,
            theme.style(Text).add_modifier(Modifier::BOLD),
        ));
        for tab in Tab::ALL {
            let style = if tab == self.tab {
                theme
                    .style(Key)
                    .add_modifier(Modifier::BOLD | Modifier::UNDERLINED)
            } else {
                theme.style(Muted)
            };
            line.push_span(Span::styled(format!(" {} ", tab.label()), style));
        }
        let stamp = format!("{}  Update {} ", local_time(v.observed_unix_ms), v.version);
        let gap = usize::from(w).saturating_sub(line.width() + stamp.len());
        line.push_span(Span::styled(
            format!("{}{stamp}", " ".repeat(gap)),
            theme.style(Muted),
        ));
        strip(frame, 0, line);
        let focus = v.focus.batch_id.as_ref().map_or("—", |id| id.as_str());
        let target = v.batches.iter().find(|b| b.batch_id.as_str() == focus);
        let mut info = Line::from(Span::styled(format!(" Focus {focus}"), theme.style(Active)));
        if let Some(b) = target {
            info.push_span(Span::styled(
                format!("  Priority {}  ", b.priority),
                theme.style(Text),
            ));
            info.push_span(Span::styled(
                b.remaining_ms
                    .map_or_else(|| timing(b), |t| format!("{} remaining", millis(t))),
                theme.style(Future),
            ));
        }
        strip(frame, 1, info);
        if self.tab == Tab::Tests
            && let Some(p) = &v.tests
        {
            let mut active = Line::from(Span::styled(
                format!(" Batch {}  ", p.request.batch.as_str()),
                theme.style(Text),
            ));
            if let Some(n) = v
                .batches
                .iter()
                .find(|b| b.batch_id == p.request.batch)
                .and_then(|b| b.pytest.as_ref())
            {
                active.push_span(Span::styled(
                    format!("Starts {}  Avoided {}  ", n.invocations, n.avoided),
                    theme.style(Ready),
                ));
            }
            for b in &p.workers {
                active.push_span(Span::styled(
                    format!("{} / {}  {} / {}  ", b.runner, b.worker, b.position, b.size),
                    theme.style(Active),
                ));
                if active.width() > usize::from(w) {
                    break;
                }
            }
            strip(frame, 2, active);
            return;
        }
        let mut hosts = Line::from(Span::styled(" Slots ", theme.style(Muted)));
        for h in v.hosts.iter().filter(|h| h.status != "removed") {
            let role = Role::status(&h.status);
            hosts.push_span(Span::styled(
                format!(
                    "{} {} {}/{}  ",
                    role.symbol(),
                    h.host.as_str(),
                    h.occupied,
                    h.slots
                ),
                theme.style(role),
            ));
            if hosts.width() > usize::from(w) {
                break;
            }
        }
        if v.hosts.iter().all(|h| h.status == "removed") {
            hosts.push_span(Span::styled("—", theme.style(Muted)));
        }
        strip(frame, 2, hosts);
    }

    pub(super) fn detail_lines(&self, v: &Status) -> Vec<String> {
        let p = self.pos();
        let i = p.index;
        match self.tab {
            Tab::Batches => v.batches.get(i).map(|b| {
                if let Some(panel) = &self.diagnosis {
                    return panel.lines(v, b);
                }
                if p.raw {
                    details::raw(b)
                } else {
                    let mut lines = vec![
                        batch_line(b),
                        timing(b),
                        format!(
                            "Time without focus  {}",
                            b.waiting_without_focus_ms
                                .map_or_else(|| "unknown".into(), millis)
                        ),
                        details::database_line(&v.database),
                    ];
                    lines.extend(details::wal_lines(&v.database, v.observed_unix_ms, None));
                    if let Some(n) = &b.pytest {
                        lines.push(test_list::counts(n));
                    }
                    lines
                }
            }),
            Tab::Hosts if self.runners.controller => Some(details::controller(v, p.raw)),
            Tab::Hosts => self.runners.get(v, i).map(|h| {
                if p.raw {
                    details::raw(h)
                } else {
                    details::observed(h, v)
                }
            }),
            Tab::Tests => v.tests.as_ref().and_then(|d| {
                let r = d.rows.get(i.checked_sub(d.first)?)?;
                let mut lines = test_list::details(d, r, p.raw);
                if !p.raw
                    && let Some(n) = v
                        .batches
                        .iter()
                        .find(|b| b.batch_id == d.request.batch)
                        .and_then(|b| b.pytest.as_ref())
                {
                    lines.push(test_list::counts(n));
                }
                Some(lines)
            }),
            Tab::History => v.events.get(i).map(|e| {
                if p.raw {
                    details::raw(e)
                } else {
                    vec![
                        format!("Time      {}", local_date_time(e.at_unix_ms)),
                        format!("Previous  {}", e.previous.as_deref().unwrap_or("—")),
                        format!("Next      {}", e.batch_id.as_deref().unwrap_or("—")),
                        format!("Reason    {}", e.cause),
                    ]
                }
            }),
        }
        .unwrap_or_else(|| vec!["Loading details".into()])
    }

    fn summary(&self, v: &Status) -> String {
        let pos = self.pos();
        match self.tab {
            Tab::Batches => v.batches.get(pos.index).map(batch_line).unwrap_or_default(),
            Tab::Tests => v.tests.as_ref().map_or_else(
                || "Tests".into(),
                |p| {
                    format!(
                        "Tests · {} / {}   All {}  Running {}  Failures {}  ·  Passed {}  Skipped {}  XFail {}  XPass {}  Strict XPASS {}  Failed {}",
                        (pos.index + 1).min(p.matches),
                        p.matches,
                        p.total,
                        p.running,
                        p.failed,
                        p.totals.passed,
                        p.totals.skipped,
                        p.totals.xfail,
                        p.totals.xpass,
                        p.totals.xpass_strict,
                        p.totals.failed
                    )
                },
            ),
            Tab::Hosts => format!(
                "Runner resources   {} / {} runners   * Controller  ·  CPU threads",
                self.runners.len(),
                v.hosts.len()
            ),
            Tab::History => format!("Focus history   {} changes", v.events.len()),
        }
    }

    fn footer(&self, frame: &mut Frame, v: &Status) {
        let h = frame.area().height;
        let t = self.theme;
        let action = if let Some((id, s)) = &self.edit {
            Line::from(vec![
                Span::styled(format!(" Priority for {id}  "), t.style(Text)),
                Span::styled(format!("{s}_   Enter confirm · Esc cancel"), t.style(Key)),
            ])
        } else if self.tab == Tab::Hosts && !self.help && !self.pos().detail {
            self.runners.command(t)
        } else if self.tab == Tab::Tests && !self.pos().detail {
            self.tests.command(t, self.help)
        } else {
            let keys: &[(&str, &str)] = if self.diagnosis.is_some() && !self.help {
                &[
                    ("Esc", "Back"),
                    ("d", "Refresh"),
                    ("↑↓", "Scroll"),
                    ("q", "Quit"),
                ]
            } else if self.help {
                &[
                    ("b", "Batches"),
                    ("t", "Tests"),
                    ("r", "Runners"),
                    ("h", "History"),
                    ("l", "Light/dark"),
                    ("x", "Raw"),
                    ("p", "Priority"),
                    ("d", "Diagnose batch"),
                ]
            } else if self.pos().detail {
                &[
                    ("Esc", "Back"),
                    ("↑↓", "Scroll"),
                    ("x", if self.pos().raw { "Formatted" } else { "Raw" }),
                    ("Tab", "View"),
                    ("?", "Help"),
                    ("q", "Quit"),
                ]
            } else {
                &[
                    ("↑↓", "Select"),
                    ("Enter", "Details"),
                    ("d", "Diagnose"),
                    ("Tab", "View"),
                    ("p", "Priority"),
                    ("?", "Help"),
                    ("q", "Quit"),
                ]
            };
            let mut line = Line::default();
            for &(k, name) in keys {
                if k == "d" && self.tab != Tab::Batches {
                    continue;
                }
                line.push_span(Span::styled(
                    format!(" {k} "),
                    t.style(Key).add_modifier(Modifier::BOLD),
                ));
                line.push_span(Span::styled(format!("{name} "), t.style(Muted)));
            }
            line
        };
        strip(
            frame,
            h.saturating_sub(3),
            Line::styled(format!(" {}", self.summary(v)), t.style(Text)),
        );
        let msg = if let Some((r, msg)) = &self.message {
            Line::styled(format!(" {}", r.label(msg)), t.style(*r))
        } else if self.tab == Tab::Tests
            && let Some(p) = &v.tests
        {
            Line::styled(format!(" {}", self.tests.legend(p)), t.style(Key))
        } else {
            Line::styled(
                format!(" {}", details::database_line(&v.database)),
                t.style(Muted),
            )
        };
        strip(frame, h.saturating_sub(2), msg);
        strip(frame, h.saturating_sub(1), action);
    }

    fn row(&self, v: &Status, i: usize, width: usize) -> Option<Line<'static>> {
        let t = self.theme;
        let mut line = Line::from(if self.pos().index == i { "› " } else { "  " });
        match self.tab {
            Tab::Batches => {
                let b = v.batches.get(i)?;
                let role = if !b.open {
                    if b.exit_code.is_some_and(|code| code != 0) {
                        Error
                    } else {
                        Ready
                    }
                } else if b.wait_reason.as_deref() == Some("disk_reserve") {
                    Error
                } else if b.running_attempts > 0 {
                    Active
                } else {
                    Future
                };
                let id = compact(b.batch_id.as_str(), width.saturating_sub(57).clamp(8, 34));
                let progress = format!(
                    "{}/{}",
                    b.total_tests.saturating_sub(b.remaining_tests),
                    b.total_tests
                );
                let n = width.saturating_sub(57).clamp(8, 34);
                line.push_span(format!("{id:<n$}  {:>5}  {progress:>11}  ", b.priority));
                line.push_span(Span::styled(format!("{} ", role.symbol()), t.style(role)));
                line.push_span(Span::styled(
                    timing(b),
                    t.style(if b.remaining_ms.is_some() {
                        Future
                    } else {
                        role
                    }),
                ));
            }
            Tab::Hosts => {
                return Some(self.runners.line(
                    t,
                    Some(self.runners.get(v, i)?),
                    v.observed_unix_ms,
                    self.pos().index == i,
                ));
            }
            Tab::History => {
                let e = v.events.get(i)?;
                let n = width.saturating_sub(46).clamp(10, 34);
                line.push_span(Span::styled(
                    format!("{:<20}  ", local_date_time(e.at_unix_ms)),
                    t.style(Muted),
                ));
                line.push_span(format!(
                    "{:<n$}  ",
                    compact(e.previous.as_deref().unwrap_or("—"), n)
                ));
                line.push_span(Span::styled(
                    format!("{:<n$}  ", compact(e.batch_id.as_deref().unwrap_or("—"), n)),
                    t.style(Active),
                ));
                line.push_span(e.cause.clone());
            }
            Tab::Tests => {
                let d = v.tests.as_ref()?;
                let r = d.rows.get(i.checked_sub(d.first)?)?;
                return Some(self.tests.lines(t, Some(r), i == self.pos().index));
            }
        }
        Some(line)
    }

    pub(super) fn paint(&self, frame: &mut Frame, v: &Status, detail: Vec<Line<'static>>) {
        let area = frame.area();
        let t = self.theme;
        frame.buffer_mut().set_style(area, t.row(false));
        self.header(frame, v);
        let width = usize::from(area.width);
        let p = self.pos();
        let title = if p.detail && self.tab == Tab::Hosts && self.runners.controller {
            " Runners › Controller".into()
        } else if p.detail {
            format!(
                " {} › {}",
                self.tab.label(),
                v.tests
                    .as_ref()
                    .filter(|_| self.tab == Tab::Tests)
                    .and_then(|d| d.rows.get(p.index.checked_sub(d.first)?))
                    .map_or_else(|| p.id.as_deref().unwrap_or("—"), |r| r.selector.as_str())
            )
        } else {
            match self.tab {
                Tab::Batches => format!(
                    "  {:<n$}  {:>5}  {:>11}  Status / finish",
                    "Batch",
                    "Prio",
                    "Done",
                    n = width.saturating_sub(57).clamp(8, 34)
                ),
                Tab::History => format!(
                    "  {:<20}  {:<n$}  {:<n$}  Reason",
                    "Time",
                    "Previous",
                    "Next",
                    n = width.saturating_sub(46).clamp(10, 34)
                ),
                Tab::Tests => String::new(),
                Tab::Hosts => String::new(),
            }
        };
        if area.height >= TOP {
            frame
                .buffer_mut()
                .set_style(Rect::new(0, TOP - 1, area.width, 1), t.row(true));
            let head = if self.tab == Tab::Hosts && !p.detail {
                self.runners.line(t, None, v.observed_unix_ms, false)
            } else if self.tab == Tab::Tests && !p.detail {
                self.tests.lines(t, None, false)
            } else {
                Line::styled(title, t.style(Key))
            };
            strip(frame, TOP - 1, head);
        }
        if p.detail {
            let panel = Paragraph::new(detail);
            frame.render_widget(
                panel.scroll((p.scroll, 0)),
                Rect::new(1, TOP, area.width.saturating_sub(1), self.rows as u16),
            );
        } else if self.tab.count(v, &self.runners) == 0 {
            let empty = match self.tab {
                Tab::Batches => "No batches",
                Tab::Hosts if !v.hosts.is_empty() => {
                    "No active runners · press a to show removed hosts"
                }
                Tab::Hosts => "No runners registered",
                Tab::History => "No focus changes yet",
                Tab::Tests if v.batches.is_empty() => "No batches",
                Tab::Tests if v.tests.is_none() => "Loading tests",
                Tab::Tests if v.tests.as_ref().is_some_and(|p| p.total > 0) => "No matching tests",
                Tab::Tests => "No tests in this batch",
            };
            strip(
                frame,
                TOP,
                Line::styled(format!(" {empty}"), t.style(Muted)),
            );
        } else {
            for j in 0..self.rows {
                let i = p.first + j;
                let Some(row) = self.row(v, i, width) else {
                    break;
                };
                let y = TOP + j as u16;
                frame
                    .buffer_mut()
                    .set_style(Rect::new(0, y, area.width, 1), t.row(p.index == i));
                strip(frame, y, row);
            }
        }
        self.footer(frame, v);
    }
}

// Wrap at grapheme boundaries. Count the same rows we render, including wide glyphs.
pub(super) fn wrap(content: Vec<String>, width: u16, theme: Theme) -> Vec<Line<'static>> {
    let mut lines = Vec::new();
    let limit = usize::from(width.saturating_sub(1)).max(1);
    for text in content {
        let role = if text.starts_with("! ") || text.starts_with("Warning ") {
            Role::Warning
        } else if text.starts_with("× ") {
            Role::Error
        } else {
            Role::Text
        };
        let line = Line::from(text);
        let mut part = String::new();
        let mut used = 0;
        for g in line.styled_graphemes(ratatui::style::Style::default()) {
            let width = Span::raw(g.symbol).width();
            if used > 0 && used + width > limit {
                lines.push(Line::styled(std::mem::take(&mut part), theme.style(role)));
                used = 0;
            }
            part.push_str(g.symbol);
            used += width;
        }
        lines.push(Line::styled(part, theme.style(role)));
    }
    lines
}
