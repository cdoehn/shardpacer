mod details;
use chrono::{DateTime, Local};
use crossterm::{
    event::{self, Event, KeyCode, KeyEventKind, KeyModifiers},
    execute, terminal,
};
use ratatui::{
    DefaultTerminal, Frame,
    layout::{Constraint, Layout},
    style::{Modifier, Style},
    text::Line,
    widgets::{Block, List, ListItem, ListState, Paragraph, Wrap},
};
use shardpacer::{
    Error, Result,
    monitor::{BatchView, PageRequest, Reader, Status},
    protocol::{Reply, Request},
    service,
};
use std::io::{self, IsTerminal};
use std::path::Path;
use std::sync::{
    Arc, Mutex,
    atomic::{AtomicBool, Ordering},
    mpsc,
};

fn duration(ms: u64) -> String {
    if ms < 1000 {
        return format!("{ms} ms");
    }
    let s = ms.div_ceil(1000);
    if s < 60 {
        return format!("{s} s");
    }
    if s.is_multiple_of(60) {
        format!("{} Minuten", s / 60)
    } else {
        format!("{} min {:02} s", s / 60, s % 60)
    }
}
fn local_time(ms: u64) -> String {
    i64::try_from(ms)
        .ok()
        .and_then(DateTime::from_timestamp_millis)
        .map(|t| t.with_timezone(&Local).format("%H:%M").to_string())
        .unwrap_or_else(|| "—".into())
}
fn timing(b: &BatchView) -> String {
    if !b.open {
        return if b.cleanup_slots > 0 {
            format!("abgeschlossen · Nachlauf {} Slots", b.cleanup_slots)
        } else {
            "abgeschlossen".into()
        };
    }
    if let (Some(at), Some(left)) = (b.estimated_finish_unix_ms, b.remaining_ms) {
        format!(
            "voraussichtlich gegen {} Uhr · noch {}",
            local_time(at),
            duration(left)
        )
    } else {
        format!(
            "Wartet · {}",
            match b.wait_reason.as_deref() {
                Some("missing_comparable_history" | "running_time_unknown") =>
                    "vergleichbare Laufzeit fehlt",
                Some("higher_priority_work") => "höher priorisierter Auftrag",
                Some("disk_reserve") => "Mindestfreiraum unterschritten",
                Some("no_ready_runner") => "kein startbereiter Runner",
                Some("awaiting_snapshot") => "Snapshot wird bereitgestellt",
                Some("awaiting_dispatch") => "Zuteilung ausstehend",
                Some("shared_fixture_teardown") => "gemeinsamer Fixture-Abbau",
                Some("required_artifacts") => "Pflichtartefakte ausstehend",
                Some("slot_release_unknown") => "Slotfreigabe ungewiss",
                Some(v) => v,
                None => "Prognose ausstehend",
            }
        )
    }
}
fn batch_line(b: &BatchView) -> String {
    format!(
        "{} · Prio {} · {}/{} erledigt · {} Versuche · {} Slots",
        b.batch_id.as_str(),
        b.priority,
        b.total_tests.saturating_sub(b.remaining_tests),
        b.total_tests,
        b.running_attempts,
        b.occupied_slots
    )
}
pub(super) fn status(socket: &Path, json: bool, query: Option<&PageRequest>) -> Result<()> {
    let mut reader = Reader::connect(socket)?;
    let v = if query.is_some() {
        reader.page(query)?
    } else {
        reader.receive()?
    };
    if json {
        println!("{}", serde_json::to_string(&v)?);
    } else {
        println!(
            "Fokus {}",
            v.focus.batch_id.as_ref().map_or("—", |id| id.as_str())
        );
        for b in &v.batches {
            println!("{} · {}", batch_line(b), timing(b));
        }
        for h in &v.hosts {
            for line in details::host_lines(h) {
                println!("{line}");
            }
        }
        if let Some(page) = &v.detail {
            details::plain_page(page);
        }
    }
    Ok(())
}
#[derive(Default)]
struct Screen {
    selected: Option<String>,
    list: ListState,
    edit: Option<(String, String)>,
    message: String,
    tab: Tab,
    test_index: usize,
    host_index: usize,
    detail_scroll: u16,
}
#[derive(Default, Debug, Clone, Copy, PartialEq, Eq)]
enum Tab {
    #[default]
    Batches,
    History,
    Hosts,
    Tests,
}
const PAGE: u16 = 16;
impl Screen {
    fn select(&mut self, v: &Status, delta: isize) {
        let index = self
            .selected
            .as_deref()
            .and_then(|id| v.batches.iter().position(|b| b.batch_id.as_str() == id))
            .unwrap_or_default();
        let next = index
            .saturating_add_signed(delta)
            .min(v.batches.len().saturating_sub(1));
        self.selected = v.batches.get(next).map(|b| b.batch_id.as_str().into());
        self.list.select(self.selected.as_ref().map(|_| next));
    }
    fn draw(&mut self, frame: &mut Frame, v: &Status) {
        self.select(v, 0);
        let [title, area, detail, footer] = Layout::vertical([
            Constraint::Length(2),
            Constraint::Min(2),
            Constraint::Length(5),
            Constraint::Length(2),
        ])
        .areas(frame.area());
        let focus = v.focus.batch_id.as_ref().map_or("—", |x| x.as_str());
        frame.render_widget(
            Paragraph::new(format!(
                "ShardPacer   ·   Fokus {focus}   ·   Stand {}\n{}",
                v.version,
                details::database_line(&v.database)
            )),
            title,
        );
        if self.tab == Tab::Tests {
            let page = v
                .detail
                .as_ref()
                .filter(|p| Some(p.batch.as_str()) == self.selected.as_deref());
            let actual = page.and_then(|p| {
                self.test_index
                    .checked_sub(p.offset as usize)
                    .and_then(|i| p.tests.get(i))
            });
            let mut lines = actual
                .map(details::test_lines)
                .unwrap_or_else(|| vec!["Testdetails werden geladen".into()]);
            if page.is_some_and(|p| p.more_attempts) {
                lines.push("Weitere Versuche mit batch attempts abrufbar".into());
            }
            let title = format!(
                "Tests · {} / {}",
                self.test_index + 1,
                page.map_or(0, |p| p.total)
            );
            frame.render_widget(
                Paragraph::new(lines.into_iter().map(Line::from).collect::<Vec<_>>())
                    .wrap(Wrap { trim: false })
                    .scroll((self.detail_scroll, 0))
                    .block(Block::bordered().title(title)),
                area,
            );
        } else if self.tab == Tab::Hosts {
            self.host_index = self.host_index.min(v.hosts.len().saturating_sub(1));
            let lines = v
                .hosts
                .get(self.host_index)
                .map(details::host_lines)
                .unwrap_or_else(|| vec!["Kein registrierter Runner".into()]);
            frame.render_widget(
                Paragraph::new(lines.into_iter().map(Line::from).collect::<Vec<_>>())
                    .wrap(Wrap { trim: false })
                    .scroll((self.detail_scroll, 0))
                    .block(Block::bordered().title("Runner-Ressourcen")),
                area,
            );
        } else if self.tab == Tab::History {
            let lines = v
                .events
                .iter()
                .map(|e| {
                    Line::from(format!(
                        "{}  {} → {}  ({})",
                        local_time(e.at_unix_ms),
                        e.previous.as_deref().unwrap_or("—"),
                        e.batch_id.as_deref().unwrap_or("—"),
                        e.cause
                    ))
                })
                .collect::<Vec<_>>();
            frame.render_widget(
                Paragraph::new(lines).block(Block::bordered().title("Fokuswechsel")),
                area,
            );
        } else {
            let entries = v
                .batches
                .iter()
                .map(|b| ListItem::new(vec![Line::from(batch_line(b)), Line::from(timing(b))]));
            frame.render_stateful_widget(
                List::new(entries)
                    .block(Block::bordered().title("Testaufträge"))
                    .highlight_symbol("› ")
                    .highlight_style(Style::new().add_modifier(Modifier::REVERSED)),
                area,
                &mut self.list,
            );
        }
        let wait = self
            .list
            .selected()
            .and_then(|i| v.batches.get(i))
            .and_then(|b| b.waiting_without_focus_ms)
            .map(duration)
            .unwrap_or_else(|| "unbekannt".into());
        let hosts = v
            .hosts
            .iter()
            .map(|h| {
                format!(
                    "{} {}/{} {}",
                    h.host.as_str(),
                    h.occupied,
                    h.slots,
                    h.reason.as_deref().unwrap_or(&h.status)
                )
            })
            .collect::<Vec<_>>()
            .join("   ");
        frame.render_widget(
            Paragraph::new(format!("Wartezeit ohne Fokus  {wait}\n{hosts}"))
                .wrap(Wrap { trim: false })
                .block(Block::bordered().title("Belegung")),
            detail,
        );
        let hint = if let Some((id, value)) = &self.edit {
            format!("Priorität für {id}  {value}   Eingabe bestätigen · Esc zurück")
        } else {
            format!(
                "↑↓ Auswahl · p Priorität · Tab Ansicht · t Tests · r Runner · q Ende\n{}",
                self.message
            )
        };
        frame.render_widget(Paragraph::new(hint), footer);
    }
    fn query(&self) -> Option<PageRequest> {
        let id = self.selected.as_deref()?;
        (self.tab == Tab::Tests).then(|| PageRequest {
            batch: id
                .to_owned()
                .try_into()
                .expect("displayed batch identifier"),
            offset: self.test_index as u64 / u64::from(PAGE) * u64::from(PAGE),
            limit: PAGE,
        })
    }
    fn navigate(&mut self, v: &Status, by: isize) {
        self.detail_scroll = 0;
        match self.tab {
            Tab::Tests => {
                let count = self
                    .list
                    .selected()
                    .and_then(|i| v.batches.get(i))
                    .map_or(0, |b| b.total_tests as usize);
                self.test_index = self
                    .test_index
                    .saturating_add_signed(by)
                    .min(count.saturating_sub(1));
            }
            Tab::Hosts => {
                self.host_index = self
                    .host_index
                    .saturating_add_signed(by)
                    .min(v.hosts.len().saturating_sub(1))
            }
            _ => {
                self.select(v, by);
                self.test_index = 0;
            }
        }
    }
    fn key(&mut self, key: event::KeyEvent, v: &Status, socket: &Path) -> Result<bool> {
        if key.kind == KeyEventKind::Release {
            return Ok(true);
        }
        if key.code == KeyCode::Char('c') && key.modifiers.contains(KeyModifiers::CONTROL) {
            return Ok(false);
        }
        if let Some((id, value)) = &mut self.edit {
            match key.code {
                KeyCode::Esc => self.edit = None,
                KeyCode::Char(c) if c.is_ascii_digit() || c == '-' && value.is_empty() => {
                    if value.len() < 21 {
                        value.push(c);
                    }
                }
                KeyCode::Backspace => {
                    value.pop();
                }
                KeyCode::Enter => match value.parse::<i64>() {
                    Ok(priority) => {
                        let req = Request::BatchSetPriority {
                            batch_id: id.clone().try_into()?,
                            priority,
                        };
                        self.message = match service::request(socket, &req) {
                            Ok(Reply::PrioritySet { .. }) => {
                                format!("{id} · Priorität {priority} bestätigt")
                            }
                            Ok(Reply::Error { message, .. }) => message,
                            Ok(_) => "Unerwartete Dienstantwort".into(),
                            Err(e) => e.to_string(),
                        };
                        self.edit = None;
                    }
                    Err(_) => self.message = "Ganze Zahl eingeben".into(),
                },
                _ => {}
            }
        } else {
            match key.code {
                KeyCode::Char('q') | KeyCode::Esc => return Ok(false),
                KeyCode::Down => self.navigate(v, 1),
                KeyCode::Up => self.navigate(v, -1),
                KeyCode::PageDown => self.navigate(v, PAGE as isize),
                KeyCode::PageUp => self.navigate(v, -(PAGE as isize)),
                KeyCode::Tab => {
                    self.detail_scroll = 0;
                    self.tab = match self.tab {
                        Tab::Batches => Tab::History,
                        Tab::History => Tab::Hosts,
                        Tab::Hosts => Tab::Tests,
                        Tab::Tests => Tab::Batches,
                    };
                }
                KeyCode::Char('t') => self.tab = Tab::Tests,
                KeyCode::Char('r') => self.tab = Tab::Hosts,
                KeyCode::Char('b') => self.tab = Tab::Batches,
                KeyCode::Right => self.detail_scroll = self.detail_scroll.saturating_add(1),
                KeyCode::Left => self.detail_scroll = self.detail_scroll.saturating_sub(1),
                KeyCode::Char('p') => {
                    if let Some(b) = self
                        .list
                        .selected()
                        .and_then(|i| v.batches.get(i))
                        .filter(|b| b.open)
                    {
                        self.edit = Some((b.batch_id.as_str().into(), String::new()));
                    }
                }
                _ => {}
            }
        }
        Ok(true)
    }
}
enum Wake {
    Page,
    Input(Event),
    Status,
    Closed(String),
}
pub(super) fn monitor(socket: &Path) -> Result<()> {
    if !io::stdin().is_terminal() || !io::stdout().is_terminal() {
        return Err(Error::Invalid(
            "monitor requires an interactive terminal".into(),
        ));
    }
    let mut reader = Reader::connect(socket)?;
    let mut overview = reader.overview()?;
    let resources = Arc::new(AtomicBool::new(false));
    let want_hosts = resources.clone();
    let (wake, events) = mpsc::channel();
    let pending = Arc::new(Mutex::new(None));
    let newest = pending.clone();
    let output = wake.clone();
    std::thread::Builder::new()
        .name("monitor-status".into())
        .spawn(move || {
            loop {
                let frame = if want_hosts.load(Ordering::Acquire) {
                    reader.receive()
                } else {
                    reader.overview()
                };
                match frame {
                    Ok(v) => {
                        let signal = newest.lock().unwrap().replace(v).is_none();
                        if signal && output.send(Wake::Status).is_err() {
                            break;
                        }
                    }
                    Err(e) => {
                        let _ = output.send(Wake::Closed(e.to_string()));
                        break;
                    }
                }
            }
        })?;
    terminal::enable_raw_mode()?;
    let _restore = Restore;
    execute!(io::stdout(), terminal::EnterAlternateScreen)?;
    let mut screen = DefaultTerminal::new(ratatui::backend::CrosstermBackend::new(io::stdout()))?;
    screen.hide_cursor()?;
    let pages = Arc::new(Mutex::new(None::<PageRequest>));
    let result = Arc::new(Mutex::new(None::<Status>));
    let (page_tx, page_rx) = mpsc::sync_channel(1);
    let work = pages.clone();
    let answer = result.clone();
    let ready = wake.clone();
    let path = socket.to_owned();
    std::thread::Builder::new()
        .name("monitor-page".into())
        .spawn(move || {
            let mut reader = None;
            while page_rx.recv().is_ok() {
                let Some(query) = work.lock().unwrap().take() else {
                    continue;
                };
                let fetched = (|| {
                    if reader.is_none() {
                        reader = Some(Reader::connect(&path)?);
                    }
                    reader
                        .as_mut()
                        .expect("connected page reader")
                        .page(Some(&query))
                })();
                match fetched {
                    Ok(v) => {
                        let signal = answer.lock().unwrap().replace(v).is_none();
                        if signal && ready.send(Wake::Page).is_err() {
                            break;
                        }
                    }
                    Err(e) => {
                        let _ = ready.send(Wake::Closed(e.to_string()));
                        break;
                    }
                }
            }
        })?;
    std::thread::Builder::new()
        .name("monitor-input".into())
        .spawn(move || {
            loop {
                match event::read() {
                    Ok(e) => {
                        if wake.send(Wake::Input(e)).is_err() {
                            break;
                        }
                    }
                    Err(e) => {
                        let _ = wake.send(Wake::Closed(e.to_string()));
                        break;
                    }
                }
            }
        })?;
    let mut ui = Screen::default();
    let mut requested = None;
    let mut detail: Option<Status> = None;
    loop {
        // Keep displaying the last complete page until its replacement arrives.
        // Mixing a fresh overview with old detail would splice different SQLite snapshots.
        let query = ui.query();
        let view = detail
            .as_ref()
            .filter(|v| {
                query.as_ref().zip(v.detail.as_ref()).is_some_and(|(q, p)| {
                    q.batch == p.batch
                        && q.offset == p.offset
                        && overview.batches.iter().any(|b| b.batch_id == p.batch)
                })
            })
            .unwrap_or(&overview);
        resources.store(ui.tab == Tab::Hosts, Ordering::Release);
        screen.draw(|f| ui.draw(f, view))?;
        let needed = ui.query().map(|q| (q, overview.version));
        if needed != requested {
            requested = needed.clone();
            if let Some((q, _)) = needed {
                *pages.lock().unwrap() = Some(q);
                let _ = page_tx.try_send(());
            }
        }
        match events.recv().map_err(|_| Error::Closed)? {
            Wake::Page => {
                if let Some(v) = result.lock().unwrap().take()
                    && v.version >= detail.as_ref().map_or(0, |d| d.version)
                    && let (Some(p), Some(q)) = (&v.detail, ui.query())
                    && p.batch == q.batch
                    && p.offset == q.offset
                {
                    requested = Some((q, overview.version.min(v.version)));
                    detail = Some(v);
                }
            }
            Wake::Status => {
                if let Some(v) = pending.lock().unwrap().take()
                    && v.version > overview.version
                {
                    overview = v;
                }
            }
            Wake::Input(Event::Key(key)) => {
                if !ui.key(key, view, socket)? {
                    break;
                }
            }
            Wake::Input(_) => {}
            Wake::Closed(why) => return Err(Error::Invalid(why)),
        }
    }
    Ok(())
}
struct Restore;
impl Drop for Restore {
    fn drop(&mut self) {
        let _ = execute!(
            io::stdout(),
            crossterm::cursor::Show,
            terminal::LeaveAlternateScreen
        );
        let _ = terminal::disable_raw_mode();
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use chrono::TimeZone;
    use ratatui::backend::TestBackend;
    use serde_json::json;

    #[test]
    fn replay_renders_the_same_durable_projection_in_terminal_and_json() {
        let wall = Local
            .with_ymd_and_hms(2026, 1, 1, 14, 58, 0)
            .unwrap()
            .timestamp_millis() as u64;
        let mut terminal = ratatui::Terminal::new(TestBackend::new(145, 26)).unwrap();
        let mut screen = Screen::default();
        for (generation, focus, remaining, slots, reason) in [
            (7, "A", Some(720_000), 1, None),
            (8, "B", None, 0, Some("disk_reserve")),
            (9, "B", Some(240_000), 1, None),
        ] {
            let frame = serde_json::json!({"version":generation,"instance":"instance","server_pid":12,"observed_unix_ms":wall,"focus":{"batch_id":focus,"generation":generation},"events":[],"hosts":[],"transfers":{"limit":4,"active":0,"waiting":0},
                "batches":[{"batch_id":focus,"priority":11,"open":true,"total_tests":15,"remaining_tests":4,"running_attempts":slots,"occupied_slots":slots,"cleanup_slots":0,"waiting_without_focus_ms":0,"estimated_finish_unix_ms":remaining.map(|ms|wall+ms),"remaining_ms":remaining,"wait_reason":reason}]});
            let status: Status =
                serde_json::from_slice(&serde_json::to_vec(&frame).unwrap()).unwrap();
            terminal.draw(|f| screen.draw(f, &status)).unwrap();
            let text = terminal
                .backend()
                .buffer()
                .content()
                .chunks(145)
                .map(|line| line.iter().map(|cell| cell.symbol()).collect::<String>())
                .collect::<Vec<_>>()
                .join("\n");
            let served = serde_json::to_value(&status).unwrap();
            assert_eq!(served["focus"], frame["focus"]);
            assert_eq!(served["batches"], frame["batches"]);
            assert!(
                text.contains(&format!("Fokus {focus}"))
                    && text.contains(&format!("Stand {generation}"))
            );
            assert!(text.contains(&format!(
                "{focus} · Prio 11 · 11/15 erledigt · {slots} Versuche · {slots} Slots"
            )));
            if let Some(ms) = remaining {
                let (at, left) = if ms == 720_000 {
                    ("15:10", "12 Minuten")
                } else {
                    ("15:02", "4 Minuten")
                };
                assert!(text.contains(&format!("voraussichtlich gegen {at} Uhr · noch {left}")));
                assert_eq!(
                    served["batches"][0]["estimated_finish_unix_ms"],
                    json!(wall + ms)
                );
            } else {
                assert!(
                    text.contains("Mindestfreiraum unterschritten")
                        && !text.contains("voraussichtlich gegen")
                );
                assert!(
                    served["batches"][0]["remaining_ms"].is_null()
                        && served["batches"][0]["estimated_finish_unix_ms"].is_null()
                );
            }
        }
    }
}
