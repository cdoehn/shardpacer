use super::*;
use Role::*;
use ratatui::{
    layout::Rect,
    style::Modifier,
    text::{Line, Span},
    widgets::Paragraph,
};

pub(super) const TOP: u16 = 4;
const FOOT: u16 = 3;

fn strip(frame: &mut Frame, y: u16, text: Line<'_>) {
    if y < frame.area().height {
        frame.render_widget(text, Rect::new(0, y, frame.area().width, 1));
    }
}

fn compact(s: &str, n: usize) -> String {
    if s.len() <= n {
        return s.to_owned();
    }
    let mut it = s.chars();
    let mut part = it.by_ref().take(n.saturating_sub(1)).collect::<String>();
    if it.next().is_some() {
        part.push('…');
    }
    part
}

impl Screen {
    fn header(&mut self, frame: &mut Frame, v: &Status) {
        let w = frame.area().width;
        let theme = self.theme;
        let mut line = Line::from(Span::styled(
            " ShardPacer ",
            theme.style(Text).add_modifier(Modifier::BOLD),
        ));
        self.tabs.clear();
        for tab in Tab::ALL {
            let style = if tab == self.tab {
                theme
                    .style(Key)
                    .add_modifier(Modifier::BOLD | Modifier::UNDERLINED)
            } else {
                theme.style(Muted)
            };
            let x = line.width() as u16;
            line.push_span(Span::styled(format!(" {} ", tab.label()), style));
            self.tabs.push((x, line.width() as u16, tab));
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
        let mut hosts = Line::from(Span::styled(" Slots ", theme.style(Muted)));
        for h in &v.hosts {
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
        if v.hosts.is_empty() {
            hosts.push_span(Span::styled("—", theme.style(Muted)));
        }
        strip(frame, 2, hosts);
    }

    fn detail_lines(&self, v: &Status) -> Vec<String> {
        let p = self.pos();
        let i = p.index;
        match self.tab {
            Tab::Batches => v.batches.get(i).map(|b| {
                if p.raw {
                    details::raw(b)
                } else {
                    vec![
                        batch_line(b),
                        timing(b),
                        format!(
                            "Time without focus  {}",
                            b.waiting_without_focus_ms
                                .map_or_else(|| "unknown".into(), millis)
                        ),
                        details::database_line(&v.database),
                    ]
                }
            }),
            Tab::Hosts => v.hosts.get(i).map(|h| {
                if p.raw {
                    details::raw(h)
                } else {
                    details::host_lines(h)
                }
            }),
            Tab::Tests => v.detail.as_ref().and_then(|d| {
                let t = d.tests.get(i.checked_sub(d.offset as usize)?)?;
                let mut lines = if p.raw {
                    details::raw(t)
                } else {
                    details::test_lines(t)
                };
                if d.more_attempts {
                    lines.push("Use batch attempts for more attempts".into());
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
            Tab::Tests => format!(
                "Tests · {} / {}   Batch {}",
                (pos.index + 1).min(self.tab.count(v)),
                self.tab.count(v),
                self.batch().unwrap_or("—")
            ),
            Tab::Hosts => format!("Runner resources   {} runners", v.hosts.len()),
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
        } else {
            let keys: &[(&str, &str)] = if self.help {
                &[
                    ("b", "Batches"),
                    ("t", "Tests"),
                    ("r", "Runners"),
                    ("h", "History"),
                    ("l", "Light/dark"),
                    ("x", "Raw"),
                    ("p", "Priority"),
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
                    ("Tab", "View"),
                    ("p", "Priority"),
                    ("?", "Help"),
                    ("q", "Quit"),
                ]
            };
            let mut line = Line::default();
            for &(k, name) in keys {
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
            Line::styled(format!(" {} {msg}", r.symbol()), t.style(*r))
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
                    Ready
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
                let h = v.hosts.get(i)?;
                let role = Role::status(&h.status);
                line.push_span(format!(
                    "{:<24}  {:>4}/{:<4}  ",
                    compact(h.host.as_str(), 24),
                    h.occupied,
                    h.slots
                ));
                line.push_span(Span::styled(
                    format!(
                        "{} {}  {}",
                        role.symbol(),
                        h.status,
                        h.reason.as_deref().unwrap_or("")
                    ),
                    t.style(role),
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
                let d = v.detail.as_ref()?;
                let test = d.tests.get(i.checked_sub(d.offset as usize)?)?;
                let state = test
                    .attempts
                    .last()
                    .map_or("waiting", |a| a.outcome.as_ref().unwrap_or(&a.state));
                let role = Role::status(state);
                line.push_span(Span::styled(
                    format!("{} {:<13}  ", role.symbol(), state),
                    t.style(role),
                ));
                line.push_span(test.selector.clone());
            }
        }
        Some(line)
    }

    pub fn draw(&mut self, frame: &mut Frame, v: &Status) {
        let area = frame.area();
        self.rows = usize::from(area.height.saturating_sub(TOP + FOOT));
        self.sync(v);
        let t = self.theme;
        frame.buffer_mut().set_style(area, t.row(false));
        self.header(frame, v);
        let width = usize::from(area.width);
        let p = self.pos();
        let title = if p.detail {
            format!(" {} › {}", self.tab.label(), p.id.as_deref().unwrap_or("—"))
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
                Tab::Tests => "  Status           Test".into(),
                Tab::Hosts => "  Runner                       Slots      Status".into(),
            }
        };
        if area.height >= TOP {
            frame
                .buffer_mut()
                .set_style(Rect::new(0, TOP - 1, area.width, 1), t.row(true));
            strip(frame, TOP - 1, Line::styled(title, t.style(Key)));
        }
        if p.detail {
            let mut lines = Vec::new();
            let limit = usize::from(area.width.saturating_sub(1)).max(1);
            for text in self.detail_lines(v) {
                let line = Line::from(text);
                let mut part = String::new();
                let mut used = 0;
                for g in line.styled_graphemes(ratatui::style::Style::default()) {
                    let width = Span::raw(g.symbol).width();
                    if used > 0 && used + width > limit {
                        lines.push(Line::from(std::mem::take(&mut part)));
                        used = 0;
                    }
                    part.push_str(g.symbol);
                    used += width;
                }
                lines.push(Line::from(part));
            }
            let max = lines.len().saturating_sub(self.rows);
            let panel = Paragraph::new(lines);
            let scroll = p.scroll.min(max.min(u16::MAX as usize) as u16);
            frame.render_widget(
                panel.scroll((scroll, 0)),
                Rect::new(1, TOP, area.width.saturating_sub(1), self.rows as u16),
            );
            self.pos_mut().scroll = scroll;
        } else if self.tab.count(v) == 0 {
            let empty = match self.tab {
                Tab::Batches => "No batches",
                Tab::Hosts => "No runners registered",
                Tab::History => "No focus changes yet",
                Tab::Tests if v.batches.is_empty() => "No batches",
                Tab::Tests if v.detail.is_none() => "Loading tests",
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
