use super::*;
use crossterm::event::{MouseButton, MouseEvent, MouseEventKind};

#[derive(Default, Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum Tab {
    #[default]
    Batches,
    Tests,
    Hosts,
    History,
}

impl Tab {
    pub const ALL: [Self; 4] = [Self::Batches, Self::Tests, Self::Hosts, Self::History];
    pub fn label(self) -> &'static str {
        match self {
            Self::Batches => "Batches",
            Self::Tests => "Tests",
            Self::Hosts => "Runners",
            Self::History => "History",
        }
    }

    pub fn count(self, v: &Status, runners: &runners::RunnerList) -> usize {
        match self {
            Self::Batches => v.batches.len(),
            Self::Tests => v.tests.as_ref().map_or(0, |p| p.matches),
            Self::Hosts => runners.len(),
            Self::History => v.events.len(),
        }
    }

    fn id(self, v: &Status, runners: &runners::RunnerList, i: usize) -> Option<String> {
        match self {
            Self::Batches => Some(v.batches.get(i)?.batch_id.as_str().into()),
            Self::Hosts => Some(runners.get(v, i)?.host.as_str().into()),
            Self::History => Some(v.events.get(i)?.generation.to_string()),
            Self::Tests => {
                let p = v.tests.as_ref()?;
                Some(p.rows.get(i.checked_sub(p.first)?)?.id.clone())
            }
        }
    }
}

#[derive(Default)]
pub(super) struct Cursor {
    pub index: usize,
    pub first: usize,
    pub id: Option<String>,
    pub detail: bool,
    pub raw: bool,
    pub scroll: u16,
}
impl Cursor {
    fn reveal(&mut self, len: usize, rows: usize) {
        self.index = self.index.min(len.saturating_sub(1));
        self.first = self
            .first
            .min(self.index)
            .min(len.saturating_sub(rows))
            .max((self.index + 1).saturating_sub(rows.max(1)));
    }
}

#[derive(Default)]
pub(super) struct Screen {
    pub tab: Tab,
    pub cursors: [Cursor; 4],
    pub edit: Option<(String, String)>,
    pub message: Option<(Role, String)>,
    pub theme: Theme,
    pub rows: usize,
    pub tests: test_list::TestList,
    pub runners: runners::RunnerList,
    pub diagnosis: Option<diagnosis::Panel>,
    pub help: bool,
    pub tabs: Vec<(u16, u16, Tab)>,
}
impl Screen {
    pub fn pos(&self) -> &Cursor {
        &self.cursors[self.tab as usize]
    }
    pub fn pos_mut(&mut self) -> &mut Cursor {
        &mut self.cursors[self.tab as usize]
    }
    pub fn batch(&self) -> Option<&str> {
        self.cursors[Tab::Batches as usize].id.as_deref()
    }

    // Resolve the viewport and row identity before painting. Input hit tests use
    // the same layout as the last frame, even when a resize is queued.
    pub fn draw(&mut self, frame: &mut Frame, v: &Status) {
        let area = frame.area();
        self.rows = usize::from(area.height.saturating_sub(views::TOP + views::FOOT));
        if self.tabs.is_empty() {
            let mut x = views::BRAND.len() as u16;
            for tab in Tab::ALL {
                let next = x + tab.label().len() as u16 + 2;
                self.tabs.push((x, next, tab));
                x = next;
            }
        }
        self.tests.width = usize::from(area.width);
        if self.tab == Tab::Hosts {
            self.runners.width = self.tests.width;
            self.runners.sync(v);
        }
        self.sync(v);
        if self.tab != Tab::Batches || !self.pos().detail || self.pos().raw {
            self.diagnosis = None;
        } else if let Some(panel) = self.diagnosis.as_mut() {
            panel.poll();
        }
        let mut lines = Vec::new();
        if self.pos().detail {
            lines = views::wrap(self.detail_lines(v), area.width, self.theme);
            let max = lines.len().saturating_sub(self.rows).min(u16::MAX as usize);
            self.pos_mut().scroll = self.pos().scroll.min(max as u16);
        }
        self.paint(frame, v, lines);
    }

    fn sync(&mut self, v: &Status) {
        for tab in [Tab::Batches, self.tab] {
            if tab == Tab::Tests && v.tests.is_none() {
                continue;
            }
            let n = tab.count(v, &self.runners);
            let pos = &mut self.cursors[tab as usize];
            if let Some(id) = &pos.id {
                let found = match tab {
                    Tab::Batches => v.batches.iter().position(|b| b.batch_id.as_str() == id),
                    Tab::Hosts => self.runners.find(v, id),
                    Tab::History => v
                        .events
                        .iter()
                        .position(|e| Some(e.generation) == id.parse().ok()),
                    Tab::Tests => v
                        .tests
                        .as_ref()
                        .and_then(|p| p.rows.iter().position(|t| &t.id == id).map(|i| i + p.first)),
                };
                if let Some(i) = found {
                    pos.index = i;
                } else if !(tab == Tab::Hosts && self.runners.controller) {
                    pos.detail = false;
                }
            }
            if tab == Tab::Tests
                && let Some(page) = &v.tests
            {
                pos.first = page.first;
                if !(page.first..page.first + page.rows.len()).contains(&pos.index) {
                    pos.index = page.first;
                }
            }
            pos.reveal(n, self.rows);
            let id = tab.id(v, &self.runners, pos.index);
            if pos.id != id {
                pos.id = id;
                if tab == Tab::Batches {
                    self.cursors[Tab::Tests as usize] = Cursor::default();
                }
            }
            if self.tab == Tab::Batches {
                break;
            }
        }
    }

    pub fn query(&self) -> Option<TestQuery> {
        let id = self.batch()?;
        (self.tab == Tab::Tests).then(|| self.tests.query(id, self.pos(), self.rows))
    }

    fn navigate(&mut self, v: &Status, by: isize) {
        let tab = self.tab;
        let n = tab.count(v, &self.runners);
        let rows = self.rows;
        let p = &mut self.cursors[tab as usize];
        if p.detail {
            p.scroll = p
                .scroll
                .saturating_add_signed(by.clamp(-32767, 32767) as i16);
        } else if n > 0 {
            let prev = p.index;
            p.index = p.index.saturating_add_signed(by);
            p.reveal(n, rows);
            p.id = tab.id(v, &self.runners, p.index);
            if tab == Tab::Batches && prev != p.index {
                self.cursors[Tab::Tests as usize] = Cursor::default();
            }
        }
    }

    fn switch(&mut self, tab: Tab) {
        self.diagnosis = None;
        self.tests.close();
        self.runners.controller = false;
        self.runners.menu = None;
        self.tab = tab;
        self.help = false;
        self.message = None;
        self.pos_mut().detail = false;
    }

    fn open(&mut self, v: &Status, raw: bool) {
        self.diagnosis = None;
        if self.pos().index < self.tab.count(v, &self.runners)
            || self.tab == Tab::Hosts && self.runners.controller
        {
            let pos = self.pos_mut();
            pos.detail = true;
            pos.raw = raw;
            pos.scroll = 0;
        }
    }

    pub fn mouse(&mut self, m: MouseEvent, v: &Status) {
        if self.edit.is_some() || self.tests.editing() {
            return;
        }
        match m.kind {
            MouseEventKind::Down(MouseButton::Left)
                if self.tab == Tab::Hosts && !self.pos().detail && m.row == views::TOP - 1 =>
            {
                self.runners.click(m.column.into())
            }
            _ if self.runners.menu.is_some() => {}
            MouseEventKind::Down(MouseButton::Left)
                if self.tab == Tab::Tests && !self.pos().detail && m.row == views::TOP - 1 =>
            {
                self.tests.click(m.column.into())
            }
            MouseEventKind::ScrollDown => self.navigate(v, 3),
            MouseEventKind::ScrollUp => self.navigate(v, -3),
            MouseEventKind::Down(MouseButton::Left) if m.row == 0 => {
                if let Some(&(_, _, tab)) = self
                    .tabs
                    .iter()
                    .find(|&&(l, r, _)| l <= m.column && m.column < r)
                {
                    self.switch(tab);
                }
            }
            MouseEventKind::Down(MouseButton::Left)
                if m.row >= views::TOP && !self.pos().detail =>
            {
                let row = (m.row - views::TOP) as usize;
                let i = self.pos().first + row;
                if row < self.rows && i < self.tab.count(v, &self.runners) {
                    self.navigate(v, i as isize - self.pos().index as isize);
                    self.open(v, false);
                }
            }
            _ => {}
        }
    }

    pub fn key(&mut self, key: event::KeyEvent, v: &Status, socket: &Path) -> Result<bool> {
        if key.kind == KeyEventKind::Release {
            return Ok(true);
        }
        if key.code == KeyCode::Char('c') && key.modifiers.contains(KeyModifiers::CONTROL) {
            return Ok(false);
        }
        if let Some((id, value)) = &mut self.edit {
            self.message = None;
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
                        self.message = Some(match service::request(socket, &req) {
                            Ok(Reply::PrioritySet { .. }) => {
                                (Role::Ready, format!("{id} · Priority {priority} confirmed"))
                            }
                            Ok(Reply::Error { message, .. }) => (Role::Error, message),
                            Ok(_) => (Role::Error, "Unexpected response from controller".into()),
                            Err(e) => (Role::Error, e.to_string()),
                        });
                        self.edit = None;
                    }
                    Err(_) => self.message = Some((Role::Error, "Enter an integer".into())),
                },
                _ => {}
            }
            return Ok(true);
        }
        self.message = None;
        if self.tab == Tab::Hosts && !self.pos().detail {
            if self.runners.key(key.code) {
                return Ok(true);
            }
            if key.code == KeyCode::Char('d') {
                self.runners.controller = true;
                self.open(v, false);
                return Ok(true);
            }
        }
        if self.tab == Tab::Tests
            && !self.pos().detail
            && self.tests.key(key.code, &mut self.message)
        {
            return Ok(true);
        }
        let page = self.rows.max(1) as isize;
        match key.code {
            KeyCode::Esc if self.help => self.help = false,
            KeyCode::Char('d') if self.tab == Tab::Batches => {
                if let Some(batch) = v.batches.get(self.pos().index)
                    && !self
                        .diagnosis
                        .as_ref()
                        .is_some_and(diagnosis::Panel::loading)
                {
                    self.open(v, false);
                    self.diagnosis = Some(diagnosis::Panel::request(socket, v, batch));
                }
            }
            KeyCode::Esc if self.pos().detail => {
                self.diagnosis = None;
                self.pos_mut().detail = false;
                self.runners.controller = false;
            }
            KeyCode::Char('q') | KeyCode::Esc => return Ok(false),
            KeyCode::Enter if !self.pos().detail => self.open(v, false),
            KeyCode::Char('x') => self.open(v, !self.pos().detail || !self.pos().raw),
            KeyCode::Down | KeyCode::Right => self.navigate(v, 1),
            KeyCode::Up | KeyCode::Left => self.navigate(v, -1),
            KeyCode::PageDown => self.navigate(v, page),
            KeyCode::PageUp => self.navigate(v, -page),
            KeyCode::Home => self.navigate(v, isize::MIN),
            KeyCode::End => self.navigate(v, isize::MAX),
            KeyCode::Tab => self.switch(Tab::ALL[(self.tab as usize + 1) % 4]),
            KeyCode::BackTab => self.switch(Tab::ALL[(self.tab as usize + 3) % 4]),
            KeyCode::Char('t') => self.switch(Tab::Tests),
            KeyCode::Char('r') => self.switch(Tab::Hosts),
            KeyCode::Char('b') => self.switch(Tab::Batches),
            KeyCode::Char('h') => self.switch(Tab::History),
            KeyCode::Char('?') => self.help = !self.help,
            KeyCode::Char('l') => self.theme.light = !self.theme.light,
            KeyCode::Char('p') => {
                if let Some(b) = v.batches.get(self.cursors[0].index).filter(|b| b.open) {
                    self.edit = Some((b.batch_id.as_str().into(), String::new()));
                }
            }
            _ => {}
        }
        Ok(true)
    }
}
