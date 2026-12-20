//! Runner rows are a permutation of the current status frame. Sorting and
//! filtering never alter the controller's snapshot or the user's selection.
use super::{KeyCode, Role, Status as Snapshot, Theme, views::compact};
use crate::presentation::{disk, memory, millis};
use ratatui::text::{Line, Span};
use shardpacer::runner::transport::RunnerView;
use std::cmp::Ordering;

#[derive(Clone, Copy, PartialEq, Eq)]
enum Column {
    Host,
    Status,
    Busy,
    Free,
    Limit,
    Cpu,
    Ram,
    Disk,
    Reserve,
    Age,
}
use Column::*;
const ALL: [Column; 10] = [
    Host, Status, Busy, Free, Limit, Cpu, Ram, Disk, Reserve, Age,
];
impl Column {
    fn label(self) -> &'static str {
        match self {
            Host => "Host",
            Status => "Status",
            Busy => "Busy",
            Free => "Free",
            Limit => "Limit",
            Cpu => "CPU",
            Ram => "Available RAM",
            Disk => "Free disk",
            Reserve => "Reserve",
            Age => "Age",
        }
    }
    fn value(self, h: &RunnerView, now: u64) -> Option<u64> {
        let r = h.resources.as_ref();
        Some(match self {
            Host | Status => return None,
            Busy => h.occupied.into(),
            Free => h.free_slots.into(),
            Limit => h.slots.into(),
            Cpu => r?.resources.cpu_threads? as u64,
            Ram => r?.resources.available_ram_bytes?,
            Disk => r?.resources.free_disk_bytes,
            Reserve => h.min_free_disk_bytes,
            Age => now.checked_sub(r?.observed_unix_ms)?,
        })
    }
    fn compare(self, a: &RunnerView, b: &RunnerView, now: u64, descending: bool) -> Ordering {
        let order = match self {
            Host => a.host.cmp(&b.host),
            Status => a.status.cmp(&b.status),
            _ => match (self.value(a, now), self.value(b, now)) {
                (Some(x), Some(y)) => x.cmp(&y),
                (Some(_), None) => return Ordering::Less,
                (None, Some(_)) => return Ordering::Greater,
                _ => Ordering::Equal,
            },
        };
        (if descending { order.reverse() } else { order }).then_with(|| a.host.cmp(&b.host))
    }
    fn cell(self, h: &RunnerView, now: u64) -> (String, Role) {
        use Role::*;
        match self {
            Host => {
                return (
                    format!("{}{}", if h.controller { "*" } else { "" }, h.host.as_str()),
                    Text,
                );
            }
            Status => {
                let role = if h.status == "disk_reserve" || Role::status(&h.status) == Error {
                    Error
                } else if h.observation_error.is_some() {
                    Warning
                } else {
                    Role::status(&h.status)
                };
                return (role.label(&h.status), role);
            }
            _ => {}
        }
        let Some(n) = self.value(h, now) else {
            return ("—".into(), Muted);
        };
        match self {
            Disk => (
                disk(n),
                if n < h.min_free_disk_bytes {
                    Warning
                } else {
                    Text
                },
            ),
            Reserve => (disk(n), Muted),
            Ram => (memory(n), Text),
            Age => (millis(n), if n >= 2000 { Warning } else { Muted }),
            Free if n > 0 => (n.to_string(), Ready),
            Busy if n > 0 => (n.to_string(), Active),
            _ => (n.to_string(), Text),
        }
    }
}

#[derive(Default)]
pub(super) struct RunnerList {
    pub width: usize,
    pub removed: bool,
    pub controller: bool,
    pub menu: Option<usize>,
    sort: Option<Column>,
    descending: bool,
    order: Vec<usize>,
    version: Option<(String, u64)>,
}

impl RunnerList {
    pub fn sync(&mut self, v: &Snapshot) {
        if self
            .version
            .as_ref()
            .is_some_and(|(id, n)| id == &v.instance && *n == v.version)
            && self.sort.is_some()
        {
            return;
        }
        self.order.clear();
        self.order.extend(
            v.hosts
                .iter()
                .enumerate()
                .filter(|(_, r)| self.removed || r.status != "removed")
                .map(|(i, _)| i),
        );
        if let Some(col) = self.sort {
            self.order.sort_unstable_by(|&a, &b| {
                col.compare(
                    &v.hosts[a],
                    &v.hosts[b],
                    v.observed_unix_ms,
                    self.descending,
                )
            });
        }
        self.version = Some((v.instance.clone(), v.version));
    }
    pub fn len(&self) -> usize {
        self.order.len()
    }
    pub fn get<'a>(&self, v: &'a Snapshot, i: usize) -> Option<&'a RunnerView> {
        v.hosts.get(*self.order.get(i)?)
    }
    pub fn find(&self, v: &Snapshot, id: &str) -> Option<usize> {
        self.order
            .iter()
            .position(|&i| v.hosts.get(i).is_some_and(|r| r.host.as_str() == id))
    }
    fn select(&mut self, c: Column) {
        self.descending = self.sort == Some(c) && !self.descending;
        self.sort = Some(c);
        self.version = None;
    }
    pub fn key(&mut self, k: KeyCode) -> bool {
        if let Some(n) = self.menu {
            match k {
                KeyCode::Enter => {
                    self.select(ALL[n]);
                    self.menu = None;
                }
                KeyCode::Esc => self.menu = None,
                KeyCode::Left | KeyCode::Up => self.menu = Some((n + ALL.len() - 1) % ALL.len()),
                KeyCode::Right | KeyCode::Down => self.menu = Some((n + 1) % ALL.len()),
                _ => {}
            }
            return true;
        }
        match k {
            KeyCode::Char('s') => self.menu = Some(self.sort.map_or(0, |c| c as usize)),
            KeyCode::Char('a') => {
                self.removed = !self.removed;
                self.version = None;
            }
            _ => return false,
        }
        true
    }
    fn layout(&self) -> Vec<(Column, usize)> {
        let mut columns = vec![
            (Host, 16),
            (Status, 15),
            (Busy, 5),
            (Free, 5),
            (Limit, 6),
            (Cpu, 4),
            (Ram, 14),
            (Disk, 11),
            (Reserve, 11),
            (Age, 10),
        ];
        let width = |cols: &[(Column, usize)]| cols.iter().map(|(_, n)| n + 2).sum::<usize>();
        for col in [Age, Reserve, Cpu, Ram, Limit, Free, Busy, Disk] {
            if width(&columns) <= self.width {
                break;
            }
            if self.sort == Some(col) {
                continue;
            }
            columns.retain(|(c, _)| *c != col);
        }
        let other = width(&columns) - columns[0].1;
        columns[0].1 = self.width.saturating_sub(other).clamp(7, 32);
        columns
    }
    pub fn click(&mut self, x: usize) {
        let mut left = 2;
        for (c, n) in self.layout() {
            if (left..left + n).contains(&x) {
                self.select(c);
                self.menu = None;
                break;
            }
            left += n + 2;
        }
    }
    pub fn line(
        &self,
        t: Theme,
        row: Option<&RunnerView>,
        now: u64,
        selected: bool,
    ) -> Line<'static> {
        let mut line = Line::from(if selected { "› " } else { "  " });
        for (c, n) in self.layout() {
            let (s, role) = row.map_or_else(
                || {
                    let arrow = if self.sort != Some(c) {
                        ""
                    } else if self.descending {
                        "↓"
                    } else {
                        "↑"
                    };
                    (format!("{}{arrow}", c.label()), Role::Key)
                },
                |h| c.cell(h, now),
            );
            let s = compact(&s, n);
            let pad = " ".repeat(n.saturating_sub(Span::raw(&s).width()));
            let text = if matches!(c, Host | Status) {
                format!("{s}{pad}  ")
            } else {
                format!("{pad}{s}  ")
            };
            line.push_span(Span::styled(text, t.style(role)));
        }
        line
    }
    pub fn command(&self, t: Theme) -> Line<'static> {
        if let Some(i) = self.menu {
            return Line::from(vec![
                Span::styled(" Sort  ", t.style(Role::Key)),
                Span::styled(format!("› {} ", ALL[i].label()), t.row(true)),
                Span::styled("  ←→ Select  Enter Apply  Esc Cancel", t.style(Role::Muted)),
            ]);
        }
        let mut line = Line::default();
        for (key, caption) in [
            ("s", "Sort"),
            (
                "a",
                if self.removed {
                    "Active only"
                } else {
                    "Show removed"
                },
            ),
            ("d", "Controller"),
            ("Enter", "Details"),
            ("?", "Help"),
            ("q", "Quit"),
        ] {
            line.push_span(Span::styled(format!(" {key} "), t.style(Role::Key)));
            line.push_span(Span::styled(format!("{caption} "), t.style(Role::Muted)));
        }
        line
    }
}
