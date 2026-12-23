use ratatui::style::{Color, Modifier, Style};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum Role {
    Error,
    Ready,
    Active,
    Future,
    Warning,
    Stopped,
    Key,
    Text,
    Muted,
    Surface,
    Selected,
}
use Role::*;

impl Role {
    fn palette(self) -> (u32, u32, Color, Color) {
        use Color::*;
        match self {
            Error => (0xff8585, 0xab2137, LightRed, Red),
            Ready => (0x65dfa1, 0x14663d, LightGreen, Green),
            Active => (0x57d9ee, 0x006374, LightCyan, Cyan),
            Future => (0xc4a2ff, 0x6938aa, LightMagenta, Magenta),
            Warning => (0xffcb68, 0x885000, LightYellow, Yellow),
            Stopped => (0xffa571, 0x9c4300, Yellow, Red),
            Key => (0x94c5ff, 0x174e96, LightBlue, Blue),
            Text => (0xe5edf7, 0x182536, White, Black),
            Muted => (0xa7b5c9, 0x4f6075, Gray, DarkGray),
            Surface => (0x101824, 0xf8fafd, Black, White),
            Selected => (0x183453, 0xe1eeff, Blue, Gray),
        }
    }

    pub(super) fn symbol(self) -> &'static str {
        match self {
            Error => "×",
            Ready => "✓",
            Active => "▶",
            Future => "◷",
            Warning => "!",
            Stopped => "■",
            _ => "·",
        }
    }

    pub(super) fn label(self, text: &str) -> String {
        format!("{} {text}", self.symbol())
    }

    pub(super) fn status(name: &str) -> Self {
        match name {
            "xpass (strict)" | "failed" | "error" | "offline" | "blocked" | "lost"
            | "unavailable" => Error,
            "passed" | "ready" | "completed" => Ready,
            "running" | "active" | "starting" | "saving" | "busy" | "transferring" => Active,
            "cancelled" | "paused" | "disabled" | "draining" => Stopped,
            "waiting" | "scheduled" | "queued" | "pending" => Future,
            "not run" | "xfail" | "skipped" | "unknown" => Muted,
            _ => Warning,
        }
    }
}

#[derive(Default, Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum Depth {
    #[default]
    Plain,
    Basic,
    Indexed,
    Rgb,
}

#[derive(Default, Clone, Copy)]
pub(super) struct Theme {
    pub light: bool,
    pub depth: Depth,
}

impl Theme {
    pub fn detect(disabled: bool) -> Self {
        let read = |key| std::env::var(key).unwrap_or_default();
        Self::choose(
            disabled,
            std::env::var_os("NO_COLOR").is_some(),
            &read("TERM"),
            &read("COLORTERM"),
            &read("COLORFGBG"),
        )
    }

    pub fn choose(disabled: bool, no_color: bool, term: &str, color: &str, bg: &str) -> Self {
        let light = matches!(bg.rsplit(';').next(), Some("7" | "15" | "231" | "255"));
        let depth = if disabled || no_color || matches!(term, "" | "dumb" | "unknown") {
            Depth::Plain
        } else if matches!(color, "truecolor" | "24bit") || term.ends_with("-direct") {
            Depth::Rgb
        } else if term.contains("256color") {
            Depth::Indexed
        } else {
            Depth::Basic
        };
        Self { light, depth }
    }

    pub fn color(self, role: Role) -> Color {
        let (dark, light, d16, l16) = role.palette();
        let [_, r, g, b] = (if self.light { light } else { dark }).to_be_bytes();
        match self.depth {
            Depth::Plain => Color::Reset,
            Depth::Basic => {
                if self.light {
                    l16
                } else {
                    d16
                }
            }
            Depth::Rgb => Color::Rgb(r, g, b),
            Depth::Indexed => {
                let level = |v: u8| {
                    if v < 48 {
                        0
                    } else if v < 115 {
                        1
                    } else {
                        2 + (v - 115) / 40
                    }
                };
                Color::Indexed(16 + 36 * level(r) + 6 * level(g) + level(b))
            }
        }
    }

    pub fn style(self, role: Role) -> Style {
        Style::default().fg(self.color(role))
    }

    pub fn row(self, selected: bool) -> Style {
        let base = self.style(Text);
        if selected {
            base.bg(self.color(Selected)).add_modifier(Modifier::BOLD)
        } else {
            base.bg(self.color(Surface))
        }
    }
}
