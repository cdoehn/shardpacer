mod details;
mod diagnosis;
use crate::presentation::{local_date_time, local_time, millis, percent};
use crossterm::{
    event::{self, Event, KeyCode, KeyEventKind, KeyModifiers},
    execute, terminal,
};
mod navigation;
mod runners;
mod test_list;
mod theme;
mod views;
use navigation::{Screen, Tab};
use ratatui::{DefaultTerminal, Frame};
use shardpacer::{
    Error, Result,
    monitor::{BatchView, PageRequest, Reader, Status, TestQuery},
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
use theme::{Role, Theme};

fn timing(b: &BatchView) -> String {
    if !b.open {
        let result = match b.exit_code {
            Some(1) => "Tests failed",
            Some(2) => "No tests",
            Some(3) => "Infrastructure failure",
            Some(4) => "Cancelled",
            _ => "Completed",
        };
        return if b.cleanup_slots > 0 {
            format!(
                "{result} · cleanup · {} pending · slots {}",
                b.running_attempts, b.cleanup_slots
            )
        } else {
            result.into()
        };
    }
    if let (Some(at), Some(left)) = (b.estimated_finish_unix_ms, b.remaining_ms) {
        format!(
            "Estimated finish {} · {} remaining",
            local_time(at),
            millis(left)
        )
    } else {
        format!(
            "Waiting · {}",
            match b.wait_reason.as_deref() {
                Some("missing_comparable_history") => "no comparable runtime",
                Some("running_time_unknown") => "running time unknown",
                Some("higher_priority_work") => "higher priority batch",
                Some("disk_reserve") => "disk space below reserve",
                Some("no_ready_runner") => "no runner ready",
                Some("awaiting_snapshot") => "preparing snapshot",
                Some("awaiting_dispatch") => "awaiting dispatch",
                Some("shared_fixture_teardown") => "shared fixture teardown",
                Some("required_artifacts") => "required artifacts pending",
                Some("slot_release_unknown") => "slot release time unknown",
                Some(v) => v,
                None => "estimate pending",
            }
        )
    }
}
fn batch_line(b: &BatchView) -> String {
    let complete = b.total_tests.saturating_sub(b.remaining_tests);
    format!(
        "{} · Priority {} · {complete}/{} complete ({}) · {} attempts · {} slots",
        b.batch_id.as_str(),
        b.priority,
        b.total_tests,
        percent(complete, b.total_tests),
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
            "Focus {}",
            v.focus.batch_id.as_ref().map_or("—", |id| id.as_str())
        );
        for b in &v.batches {
            println!("{} · {}", batch_line(b), timing(b));
        }
        for line in details::controller(&v, false) {
            println!("{line}");
        }
        for h in &v.hosts {
            for line in details::observed(h, &v) {
                println!("{line}");
            }
        }
        if let Some(page) = &v.detail {
            details::plain_page(page);
        }
    }
    Ok(())
}
enum Wake {
    Page,
    Input(Event),
    Status,
    Closed(String),
}
pub(super) fn monitor(socket: &Path, no_color: bool) -> Result<()> {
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
    execute!(
        io::stdout(),
        terminal::EnterAlternateScreen,
        event::EnableMouseCapture
    )?;
    let mut screen = DefaultTerminal::new(ratatui::backend::CrosstermBackend::new(io::stdout()))?;
    screen.hide_cursor()?;
    let pages = Arc::new(Mutex::new(None::<TestQuery>));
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
                        .tests(&query)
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
    let mut ui = Screen {
        theme: Theme::detect(no_color),
        ..Default::default()
    };
    let mut requested = None;
    let mut detail: Option<Status> = None;
    loop {
        // Keep displaying the last complete page until its replacement arrives.
        // Mixing a fresh overview with old detail would splice different SQLite snapshots.
        let query = ui.query();
        let view = detail
            .as_ref()
            .filter(|v| {
                query.as_ref().zip(v.tests.as_ref()).is_some_and(|(q, p)| {
                    q.batch == p.request.batch
                        && q.column == p.request.column
                        && q.ascending == p.request.ascending
                        && q.filters == p.request.filters
                        && (q.offset == p.first || q.offset == p.request.offset)
                        && overview
                            .batches
                            .iter()
                            .any(|b| b.batch_id == p.request.batch)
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
                    && let (Some(p), Some(q)) = (&v.tests, ui.query())
                    && p.request == q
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
            Wake::Input(Event::Mouse(mouse)) => ui.mouse(mouse, view),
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
            event::DisableMouseCapture,
            crossterm::cursor::Show,
            terminal::LeaveAlternateScreen
        );
        let _ = terminal::disable_raw_mode();
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use chrono::Local;
    use chrono::TimeZone;
    use ratatui::backend::TestBackend;
    use serde_json::json;

    #[test]
    fn empty_views_explain_why_no_rows_are_visible() {
        let value: Status = serde_json::from_value(json!({
            "version":1,"instance":"instance","server_pid":12,"observed_unix_ms":0,
            "focus":{"batch_id":null,"generation":0},"events":[],"hosts":[],"batches":[],
            "transfers":{"limit":4,"active":0,"waiting":0}
        }))
        .unwrap();
        let mut terminal = ratatui::Terminal::new(TestBackend::new(120, 24)).unwrap();
        for (tab, expected) in [
            (Tab::Batches, "No batches"),
            (Tab::History, "No focus changes yet"),
            (Tab::Hosts, "No runners registered"),
            (Tab::Tests, "No batches"),
        ] {
            let mut view = Screen {
                tab,
                ..Default::default()
            };
            terminal.draw(|f| view.draw(f, &value)).unwrap();
            let text: String = terminal
                .backend()
                .buffer()
                .content()
                .iter()
                .map(|cell| cell.symbol())
                .collect();
            assert!(text.contains(expected), "{tab:?} {text}");
            assert!(!text.contains("Estimated finish"));
        }
    }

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
                text.contains(&format!("Focus {focus}"))
                    && text.contains(&format!("Update {generation}"))
            );
            assert!(text.contains(&format!(
                "{focus} · Priority 11 · 11/15 complete (73.33 %) · {slots} attempts · {slots} slots"
            )));
            if let Some(ms) = remaining {
                let (at, left) = if ms == 720_000 {
                    ("15:10", "12 min")
                } else {
                    ("15:02", "4 min")
                };
                assert!(text.contains(&format!("Estimated finish {at} · {left} remaining")));
                assert_eq!(
                    served["batches"][0]["estimated_finish_unix_ms"],
                    json!(wall + ms)
                );
            } else {
                assert!(
                    text.contains("disk space below reserve") && !text.contains("Estimated finish")
                );
                assert!(
                    served["batches"][0]["remaining_ms"].is_null()
                        && served["batches"][0]["estimated_finish_unix_ms"].is_null()
                );
            }
        }
    }
}

#[cfg(test)]
mod navigation_tests;
