use super::*;
use crossterm::event::{KeyEvent, MouseButton, MouseEvent, MouseEventKind};
use ratatui::{
    Terminal,
    backend::TestBackend,
    buffer::Buffer,
    style::{Color, Modifier},
};
use serde_json::json;
use theme::Depth;

fn fixture() -> Status {
    let batches:Vec<_>=(0..60).map(|i|json!({
        "batch_id":format!("batch-{i:02}"),"priority":i,"open":true,"total_tests":60,"remaining_tests":4,
        "running_attempts":0,"occupied_slots":0,"cleanup_slots":0,"wait_reason":"disk_reserve"
    })).collect();
    let hosts:Vec<_>=(0..60).map(|i|json!({
        "host":format!("host-{i:02}"),"slots":3,"occupied":1,"free_slots":2,"status":"offline",
        "min_free_disk_bytes":10_000_000_000_u64,"packet_limit_bytes":4096,"prefetch_ram_budget_bytes":1048576
    })).collect();
    let events:Vec<_>=(0..60).map(|i|json!({
        "generation":i,"batch_id":format!("next-{i:02}"),"previous":"last","cause":"priority","at_unix_ms":0
    })).collect();
    let rows: Vec<_> = (0..60)
        .map(|i| shardpacer::monitor::TestRow {
            id: format!("id-{i}"),
            selector: format!("test-{i:02}"),
            status: "Waiting".into(),
            ..Default::default()
        })
        .collect();
    let request =
        test_list::TestList::default().query("batch-00", &navigation::Cursor::default(), 60);
    serde_json::from_value(json!({
        "version":3,"instance":"instance","server_pid":12,"observed_unix_ms":0,
        "focus":{"batch_id":"batch-00","generation":1},"events":events,"hosts":hosts,"batches":batches,
        "tests":{"request":request,"rows":rows,"total":60,"matches":60,"running":0,"failed":0,"exact":0,"reused":0,"first":0,"workers":[]},
        "transfers":{"limit":4,"active":0,"waiting":0}
    })).unwrap()
}
fn render(s: &mut Screen, v: &Status, w: u16, h: u16) -> Buffer {
    let mut term = Terminal::new(TestBackend::new(w, h)).unwrap();
    term.draw(|f| s.draw(f, v)).unwrap();
    term.backend().buffer().clone()
}
fn row(buf: &Buffer, y: u16) -> String {
    (0..buf.area.width).map(|x| buf[(x, y)].symbol()).collect()
}
fn key(s: &mut Screen, v: &Status, code: KeyCode) {
    assert!(
        s.key(
            KeyEvent::new(code, KeyModifiers::NONE),
            v,
            Path::new("/unused")
        )
        .unwrap()
    );
}
fn click(s: &mut Screen, v: &Status, x: u16, y: u16) {
    s.mouse(
        MouseEvent {
            kind: MouseEventKind::Down(MouseButton::Left),
            column: x,
            row: y,
            modifiers: KeyModifiers::NONE,
        },
        v,
    );
}

#[test]
fn four_views_fit_single_line_rows_and_keep_selection_across_click_tab_escape_and_resize() {
    for (width, height) in [(80, 24), (140, 40)] {
        let v = fixture();
        let mut s = Screen::default();
        for (tab, prefix) in Tab::ALL
            .into_iter()
            .zip(["batch-", "test-", "host-", "next-"])
        {
            let b = render(&mut s, &v, width, height);
            assert_eq!(s.tab, tab);
            for i in 0..16 {
                let text = row(&b, views::TOP + i);
                assert!(text.contains(&format!("{prefix}{i:02}")), "{tab:?} {text}");
            }
            assert!(
                b.content()
                    .iter()
                    .all(|cell| !("─│┌┐└┘╭╮╰╯".contains(cell.symbol())))
            );
            let x = s.tabs[tab as usize].0 + 1;
            assert!(
                b[(x, 0)]
                    .modifier
                    .contains(Modifier::BOLD | Modifier::UNDERLINED)
            );
            click(&mut s, &v, 5, views::TOP + 4);
            assert!(s.pos().detail);
            assert!(row(&render(&mut s, &v, width, height), views::TOP - 1).contains("›"));
            key(&mut s, &v, KeyCode::Esc);
            assert_eq!(s.pos().index, 4);
            key(&mut s, &v, KeyCode::PageDown);
            let before = (s.pos().index, s.pos().first, s.pos().id.clone());
            assert!(before.1 > 0);
            key(&mut s, &v, KeyCode::Enter);
            render(&mut s, &v, width, height);
            key(&mut s, &v, KeyCode::Esc);
            key(&mut s, &v, KeyCode::Tab);
            click(&mut s, &v, x, 0);
            assert_eq!((s.pos().index, s.pos().first, s.pos().id.clone()), before);
            key(&mut s, &v, KeyCode::Tab);
        }
        for (c, tab) in [
            ('t', Tab::Tests),
            ('r', Tab::Hosts),
            ('h', Tab::History),
            ('b', Tab::Batches),
        ] {
            key(&mut s, &v, KeyCode::Char(c));
            assert_eq!(s.tab, tab);
            let id = s.pos().id.clone();
            for size in [(45, 12), (1, 1), (80, 24), (140, 40)] {
                render(&mut s, &v, size.0, size.1);
                assert_eq!(s.pos().id, id);
            }
        }
    }
}

#[test]
fn live_reordering_preserves_batch_host_history_and_test_identity() {
    let mut v = fixture();
    let mut s = Screen::default();
    for tab in Tab::ALL {
        s.tab = tab;
        render(&mut s, &v, 80, 24);
        let id = s.pos().id.clone();
        match tab {
            Tab::Batches => v.batches.reverse(),
            Tab::Hosts => v.hosts.reverse(),
            Tab::History => v.events.reverse(),
            Tab::Tests => v.tests.as_mut().unwrap().rows.reverse(),
        }
        render(&mut s, &v, 80, 24);
        assert_eq!(s.pos().id, id);
        assert_eq!(s.pos().index, 59);
        assert_eq!(s.batch(), Some("batch-00"));
    }
}

fn luminance(color: Color) -> f64 {
    let Color::Rgb(r, g, b) = color else {
        panic!("expected true color")
    };
    let linear = |x: u8| {
        let c = f64::from(x) / 255.0;
        if c <= 0.04045 {
            c / 12.92
        } else {
            ((c + 0.055) / 1.055).powf(2.4)
        }
    };
    0.2126 * linear(r) + 0.7152 * linear(g) + 0.0722 * linear(b)
}
#[test]
fn exact_palettes_contrast_status_text_and_selected_rows_work_with_or_without_color() {
    use Role::*;
    let v = fixture();
    for light in [false, true] {
        let palette = Theme {
            light,
            depth: Depth::Rgb,
        };
        for (role, dark, bright) in [
            (Error, 0xff8585u32, 0xab2137u32),
            (Ready, 0x65dfa1, 0x14663d),
            (Active, 0x57d9ee, 0x006374),
            (Future, 0xc4a2ff, 0x6938aa),
            (Warning, 0xffcb68, 0x885000),
            (Stopped, 0xffa571, 0x9c4300),
            (Key, 0x94c5ff, 0x174e96),
            (Text, 0xe5edf7, 0x182536),
            (Muted, 0xa7b5c9, 0x4f6075),
            (Surface, 0x101824, 0xf8fafd),
            (Selected, 0x183453, 0xe1eeff),
        ] {
            let [_, r, g, b] = (if light { bright } else { dark }).to_be_bytes();
            assert_eq!(palette.color(role), Color::Rgb(r, g, b));
            if !matches!(role, Surface | Selected) {
                for bg in [Surface, Selected] {
                    let a = luminance(palette.color(role));
                    let b = luminance(palette.color(bg));
                    assert!(
                        (a.max(b) + 0.05) / (a.min(b) + 0.05) >= 4.5,
                        "{role:?} {bg:?}"
                    );
                }
            }
        }
        let bg = if light { "0;15" } else { "15;0" };
        for (disabled, no_color, term, hint, depth) in [
            (true, false, "xterm-256color", "truecolor", Depth::Plain),
            (false, true, "xterm-256color", "truecolor", Depth::Plain),
            (false, false, "dumb", "", Depth::Plain),
            (false, false, "xterm", "", Depth::Basic),
            (false, false, "xterm-256color", "", Depth::Indexed),
            (false, false, "xterm-256color", "truecolor", Depth::Rgb),
        ] {
            let theme = Theme::choose(disabled, no_color, term, hint, bg);
            assert_eq!(theme.depth, depth);
            assert_eq!(theme.light, light);
            let mut s = Screen {
                theme,
                tab: Tab::Hosts,
                ..Default::default()
            };
            let b = render(&mut s, &v, 80, 24);
            let y = views::TOP;
            let name = row(&b, y);
            assert!(name.starts_with("› host-00") && name.contains("× offline"));
            let x = name.chars().position(|c| c == '×').unwrap() as u16;
            assert_eq!(b[(x, y)].fg, theme.color(Error));
            assert_eq!(b[(x, y)].fg, b[(x, y + 1)].fg);
            assert_eq!(b[(79, y)].bg, theme.color(Selected));
            assert!(b[(3, y)].modifier.contains(Modifier::BOLD));
            assert!(b.content().iter().all(|cell| {
                !cell
                    .modifier
                    .intersects(Modifier::SLOW_BLINK | Modifier::RAPID_BLINK)
            }));
            if depth == Depth::Plain {
                assert!(
                    b.content()
                        .iter()
                        .all(|c| c.fg == Color::Reset && c.bg == Color::Reset)
                );
            }
            key(&mut s, &v, KeyCode::Char('p'));
            key(&mut s, &v, KeyCode::Enter);
            let error = render(&mut s, &v, 80, 24);
            assert!(row(&error, 22).contains("× Enter an integer"));
            assert_eq!(error[(1, 22)].fg, theme.color(Error));
            assert!(row(&error, 23).contains("Priority for batch-00"));
        }
    }
}

#[test]
fn wrapped_detail_scroll_stops_at_content_and_back_returns_to_same_row() {
    let mut s = Screen::default();
    let mut v = fixture();
    v.events[0].cause = "界e\u{301}".repeat(120);
    s.tab = Tab::History;
    render(&mut s, &v, 80, 24);
    key(&mut s, &v, KeyCode::Enter);
    key(&mut s, &v, KeyCode::End);
    let b = render(&mut s, &v, 40, 12);
    assert!(s.pos().scroll > 0);
    assert!(row(&b, 8).contains("界 e\u{301}"), "{:?}", row(&b, 8));
    render(&mut s, &v, 140, 40);
    assert_eq!(s.pos().scroll, 0);
    key(&mut s, &v, KeyCode::Esc);
    assert_eq!(s.pos().index, 0);
    assert!(!s.pos().detail);
}

#[test]
fn sort_menu_filter_prompts_and_phase_headers_work_without_color() {
    use shardpacer::monitor::Column;
    let v = fixture();
    let mut s = Screen {
        tab: Tab::Tests,
        ..Default::default()
    };
    let b = render(&mut s, &v, 140, 40);
    let header = row(&b, 3);
    for c in Column::ALL {
        assert!(header.contains(&format!("{c:?}")), "{header}");
    }
    assert!(header.contains("Total↓"));
    let x = header.chars().position(|ch| ch == 'T').unwrap();
    click(&mut s, &v, x as u16, 3);
    assert_eq!(s.query().unwrap().column, Column::Test);
    key(&mut s, &v, KeyCode::Char('s'));
    let menu = render(&mut s, &v, 80, 24);
    assert!(row(&menu, 23).contains("› Test↑"));
    key(&mut s, &v, KeyCode::Enter);
    assert!(!s.query().unwrap().ascending);
    for input in ["/test[x]", "fFailed", "uwork-1", "m0.000000017"] {
        for ch in input.chars() {
            key(&mut s, &v, KeyCode::Char(ch));
        }
        key(&mut s, &v, KeyCode::Enter);
    }
    let before = s.query().unwrap();
    assert_eq!(before.filters.text, "test[x]");
    assert_eq!(before.filters.status, "Failed");
    assert_eq!(before.filters.runner, "work-1");
    assert_eq!(before.filters.minimum_ns, Some(17));
    key(&mut s, &v, KeyCode::Enter);
    key(&mut s, &v, KeyCode::Esc);
    key(&mut s, &v, KeyCode::Char('r'));
    key(&mut s, &v, KeyCode::Char('t'));
    assert_eq!(s.query().unwrap(), before);
    for (c, status) in [('1', "Running"), ('2', "Failed"), ('0', "")] {
        key(&mut s, &v, KeyCode::Char(c));
        assert_eq!(s.query().unwrap().filters.status, status);
    }
    assert_eq!(s.query().unwrap().filters, Default::default());
    key(&mut s, &v, KeyCode::Char('v'));
    let total = row(&render(&mut s, &v, 140, 40), 3);
    assert!(total.contains("Total") && !total.contains("Setup"));
    key(&mut s, &v, KeyCode::Char('v'));
    let phases = row(&render(&mut s, &v, 80, 24), 3);
    assert!(phases.contains("Setup") && phases.contains("Teardown") && !phases.contains("Total"));
}

#[test]
fn runner_sort_uses_exact_bytes_and_exposes_independent_ssh_and_wal_counters() {
    let mut v = fixture();
    v.observed_unix_ms = 60_000;
    v.hosts.truncate(4);
    v.hosts[3].capacity.status = "removed".into();
    for (i, h) in v.hosts.iter_mut().take(2).enumerate() {
        h.capacity.status = "ready".into();
        h.resources=Some(serde_json::from_value(json!({
            "observed_unix_ms":58_500,
            "free_disk_bytes":10_000_000_000_u64-i as u64,
            "available_ram_bytes":2_147_483_648_u64,
            "cpu_threads":12, "database":{"wal_bytes":8_000_000_000_u64,"wal":{"backlog_frames":0,"measured_unix_ms":58_000,"progress_unix_ms":58_000}},
            "code_cache":shardpacer::runner::resources::CacheUsage::default(),
            "bytecode":shardpacer::runner::resources::BytecodeUsage::default(),
            "workspace_bytes":0,"unacknowledged_results":0,"unacknowledged_required_bytes":0,"optional_spool_bytes":0
        })).unwrap());
        h.capacity.ssh_rejections.runtime.count = 4;
        h.capacity.ssh_rejections.probe.count = 7;
        h.last_ack_unix_ms = Some(58_000);
    }
    let mut s = Screen {
        tab: Tab::Hosts,
        ..Default::default()
    };
    let b = render(&mut s, &v, 140, 40);
    let col = row(&b, 3).find("Free disk").unwrap() as u16;
    assert_eq!(s.runners.len(), 3);
    click(&mut s, &v, col, 3);
    let b = render(&mut s, &v, 140, 40);
    assert!(row(&b, 4).contains("host-01"));
    assert!(row(&b, 5).contains("host-00") && row(&b, 6).contains("host-02"));
    assert_eq!(s.pos().id.as_deref(), Some("host-00"));
    key(&mut s, &v, KeyCode::Enter);
    let d = s.detail_lines(&v).join("\n");
    for term in [
        "SSH runtime rejections 4",
        "SSH probe rejections 7",
        "WAL 8 GB",
        "Pending frames  0",
        "CPU threads  12",
        "2 s ago",
    ] {
        assert!(d.contains(term), "{term} missing in {d}");
    }
    assert!(!d.contains("! WAL"));
    key(&mut s, &v, KeyCode::Esc);
    click(&mut s, &v, col, 3);
    let b = render(&mut s, &v, 140, 40);
    assert!(row(&b, 4).contains("host-00") && row(&b, 6).contains("host-02"));
    key(&mut s, &v, KeyCode::Char('a'));
    render(&mut s, &v, 80, 24);
    assert_eq!(s.runners.len(), 4);
    v.hosts.clear();
    v.version += 1;
    render(&mut s, &v, 80, 24);
    key(&mut s, &v, KeyCode::Char('d'));
    assert!(
        s.detail_lines(&v)
            .join("\n")
            .contains("Pending frames  Unknown")
    );
}

#[test]
fn runner_age_menu_and_details_survive_midnight_disconnect_removal_and_return() {
    use chrono::{Local, TimeZone};
    let mut v = fixture();
    v.hosts.truncate(2);
    let midnight = Local
        .with_ymd_and_hms(2026, 1, 1, 0, 0, 0)
        .unwrap()
        .timestamp_millis() as u64;
    v.observed_unix_ms = midnight + 1000;
    let h = &mut v.hosts[0];
    h.controller = true;
    h.capacity.status = "ready".into();
    h.last_ack_unix_ms = Some(midnight - 1000);
    h.resources = Some(
        serde_json::from_value({
            let mut r =
                serde_json::to_value(shardpacer::runner::resources::Resources::default()).unwrap();
            r["observed_unix_ms"] = (midnight - 500).into();
            r["database"]["free_disk_bytes"] = 9_999_999_999u64.into();
            r["database"]["wal"]["stalled"] = true.into();
            r["database"]["wal"]["backlog_frames"] = 8.into();
            r
        })
        .unwrap(),
    );
    h.capacity.ssh_capacity=Some(serde_json::from_value(json!({"measured_unix_ms":midnight-250,"status":"Warning","workers":4,"target":12,"observed":8,"recommended_max_sessions":12})).unwrap());
    let mut s = Screen {
        tab: Tab::Hosts,
        ..Default::default()
    };
    render(&mut s, &v, 80, 24);
    key(&mut s, &v, KeyCode::Char('s'));
    key(&mut s, &v, KeyCode::Left);
    assert!(row(&render(&mut s, &v, 80, 24), 23).contains("› Age"));
    key(&mut s, &v, KeyCode::Enter);
    let buf = render(&mut s, &v, 80, 24);
    assert!(row(&buf, 3).contains("Age↑"));
    assert!(row(&buf, 4).contains("*host-00") && row(&buf, 4).contains("1.5 s"));
    key(&mut s, &v, KeyCode::Enter);
    let d = s.detail_lines(&v).join("\n");
    for term in [
        "31 Dec 2025 23:59:59",
        "2 s ago",
        "! Warning",
        "! WAL disk below reserve",
        "! WAL checkpoint stalled",
    ] {
        assert!(d.contains(term), "{term} missing in {d}");
    }
    v.version += 1;
    v.hosts[0].resources = None;
    v.hosts[0].capacity.status = "offline".into();
    v.hosts[0].observation_error = Some("connection lost".into());
    render(&mut s, &v, 38, 12);
    let d = s.detail_lines(&v).join("\n");
    assert!(d.contains("connection lost") && !d.contains("Pending frames"));
    v.version += 1;
    v.hosts[0].capacity.status = "removed".into();
    render(&mut s, &v, 38, 12);
    assert!(!s.pos().detail && s.pos().id.as_deref() == Some("host-01"));
    v.instance = "replacement".into();
    v.hosts[0].capacity.status = "ready".into();
    v.hosts[0].last_ack_unix_ms = None;
    render(&mut s, &v, 38, 12);
    assert_eq!(s.runners.len(), 2);
    assert_eq!(s.pos().id.as_deref(), Some("host-01"));
    key(&mut s, &v, KeyCode::Home);
    key(&mut s, &v, KeyCode::Enter);
    assert!(
        s.detail_lines(&v)
            .join("\n")
            .contains("Last confirmed ACK  Unknown")
    );
}

#[test]
fn all_legacy_batch_reasons_are_available_in_english_in_narrow_details() {
    let mut v = fixture();
    let mut s = Screen::default();
    render(&mut s, &v, 40, 9);
    key(&mut s, &v, KeyCode::Enter);
    for (reason, phrase) in [
        ("missing_comparable_history", "no comparable runtime"),
        ("running_time_unknown", "running time unknown"),
        ("higher_priority_work", "higher priority batch"),
        ("disk_reserve", "disk space below reserve"),
        ("no_ready_runner", "no runner ready"),
        ("awaiting_snapshot", "preparing snapshot"),
        ("awaiting_dispatch", "awaiting dispatch"),
        ("shared_fixture_teardown", "shared fixture teardown"),
        ("required_artifacts", "required artifacts pending"),
        ("slot_release_unknown", "slot release time unknown"),
        ("unrecognized new reason", "unrecognized new reason"),
    ] {
        v.batches[0].wait_reason = Some(reason.into());
        let details = s.detail_lines(&v).join("\n");
        assert!(details.contains(phrase) && details.contains("Time without focus"));
    }
    v.batches[0].wait_reason = None;
    assert!(s.detail_lines(&v).join("\n").contains("estimate pending"));
}

#[test]
fn batch_diagnosis_opens_on_d_and_closes_without_changing_selection() {
    let v = fixture();
    let mut s = Screen::default();
    render(&mut s, &v, 48, 12);
    key(&mut s, &v, KeyCode::Down);
    key(&mut s, &v, KeyCode::Char('d'));
    render(&mut s, &v, 48, 12);
    assert!(s.pos().detail);
    assert!(s.detail_lines(&v)[0].contains("Diagnosis"));
    key(&mut s, &v, KeyCode::Esc);
    assert!(s.diagnosis.is_none());
    assert_eq!(s.batch(), Some("batch-01"));
}

#[test]
fn batch_diagnosis_is_requested_once_and_never_used_for_another_batch() {
    use shardpacer::{inspection::diagnosis::Report, protocol};
    use std::{
        io::BufReader,
        os::unix::net::UnixListener,
        time::{Duration, Instant},
    };
    let temp = tempfile::tempdir().unwrap();
    let socket = temp.path().join("control");
    let listener = UnixListener::bind(&socket).unwrap();
    let mut v = fixture();
    let mut s = Screen::default();
    let diagnose = KeyEvent::new(KeyCode::Char('d'), KeyModifiers::NONE);
    render(&mut s, &v, 38, 12);
    s.key(diagnose, &v, &socket).unwrap();
    let (mut client, _) = listener.accept().unwrap();
    client
        .set_read_timeout(Some(Duration::from_secs(3)))
        .unwrap();
    let Some(Request::BatchDiagnose { batch_id }) =
        protocol::read(&mut BufReader::new(&client)).unwrap()
    else {
        panic!("expected a diagnosis query")
    };
    assert_eq!(batch_id.as_str(), "batch-00");
    // A redraw and a second key during a pending read must not issue another query.
    s.key(diagnose, &v, &socket).unwrap();
    render(&mut s, &v, 28, 12);
    assert!(s.detail_lines(&v).join(" ").contains("Loading diagnosis"));
    let report = Report {
        batch_id,
        exit_code: None,
        selected_tests: 60,
        confirmed_tests: 56,
        cleaned_attempts: 0,
        groups: vec![],
    };
    protocol::write(
        &mut client,
        &Reply::Diagnosis {
            report: Box::new(report),
        },
    )
    .unwrap();
    let deadline = Instant::now() + Duration::from_secs(3);
    while s.diagnosis.as_ref().unwrap().loading() {
        assert!(Instant::now() < deadline);
        render(&mut s, &v, 32, 12);
        std::thread::yield_now();
    }
    let lines = s.detail_lines(&v).join(" ");
    assert!(lines.contains("partial results") && lines.contains("No confirmed failures"));
    v.batches[0].remaining_tests = 1;
    render(&mut s, &v, 25, 12);
    assert!(s.detail_lines(&v)[0].contains("Outdated"));
    v.instance = "replacement".into();
    render(&mut s, &v, 25, 12);
    assert!(!s.detail_lines(&v).join(" ").contains("batch-00"));
    key(&mut s, &v, KeyCode::Esc);
    key(&mut s, &v, KeyCode::Down);
    key(&mut s, &v, KeyCode::Enter);
    render(&mut s, &v, 40, 12);
    assert!(s.detail_lines(&v)[0].contains("batch-01"));
    assert!(s.diagnosis.is_none());
    listener.set_nonblocking(true).unwrap();
    assert_eq!(
        listener.accept().unwrap_err().kind(),
        std::io::ErrorKind::WouldBlock
    );
}
