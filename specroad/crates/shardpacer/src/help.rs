use super::Cli;
use clap::{Command, CommandFactory, FromArgMatches};
use std::fmt::Write;
use std::io::IsTerminal;

const HEADING: &str = "1;38;2;255;204;136";
const COMMAND: &str = "1;38;2;244;183;206";
const OPTION: &str = "1;38;2;195;203;255";
const LITERAL: &str = "38;2;165;229;224";
const RULE: &str = "38;2;168;132;155";
const NOTE: &str = "38;2;208;177;194";

struct Page {
    content: String,
    colour: bool,
}
impl Page {
    fn span(&mut self, text: &str, style: &str) {
        if self.colour {
            write!(self.content, "\x1b[{style}m{text}\x1b[0m").unwrap();
        } else {
            self.content.push_str(text);
        }
    }
    fn line(&mut self, text: &str, style: &str) {
        self.span(text, style);
        self.content.push('\n');
    }
    fn heading(&mut self, text: &str) {
        self.content.push('\n');
        self.span(text, HEADING);
        self.line("  ────────────────────", RULE);
    }
}
fn example(path: &str) -> String {
    let args = match path {
        "shardpacer" | "shardpacer server" => "status",
        "shardpacer runner" => "list",
        "shardpacer runner add" => "worker-a --ssh christian@worker-a --slots 2",
        "shardpacer runner set-slots" => "worker-a 2",
        "shardpacer runner set-performance" => "worker-a --profile build-host",
        "shardpacer runner show" | "shardpacer runner check" | "shardpacer runner remove" => {
            "worker-a"
        }
        "shardpacer batch" => "list",
        "shardpacer test" => "list --repo . --snapshot WORKTREE --env python3",
        "shardpacer test list" => "--repo . --snapshot WORKTREE --env python3",
        "shardpacer batch submit" => {
            "--repo . --snapshot WORKTREE --env python3 --all --priority 5"
        }
        "shardpacer batch set-priority" => "\"$BATCH\" 5",
        "shardpacer attempt" => "show \"$ATTEMPT\"",
        "shardpacer artifact" => "get \"$SHA256\" --output result.bin",
        "shardpacer artifact get" => "\"$SHA256\" --output result.bin",
        "shardpacer calibration" => "list",
        "shardpacer calibration run" => {
            "worker-a --repo . --snapshot WORKTREE --env python3 --tests-from nodes.txt --workers 1,2"
        }
        "shardpacer calibration show" | "shardpacer calibration cancel" => "\"$CALIBRATION\"",
        "shardpacer config" => "list",
        "shardpacer config get" => "slots --runner worker-a",
        "shardpacer config set" => "slots 2 --runner worker-a",
        "shardpacer timing" => "list --repo .",
        "shardpacer timing list" => "--repo .",
        "shardpacer timing remeasure" => {
            "--repo . --test-id \"$TEST_ID\" --runner worker-a --env python3"
        }
        "shardpacer clean" => "timings --all",
        "shardpacer clean status" => "\"$CLEAN_ID\"",
        p if p.starts_with("shardpacer clean ") => "--all",
        p if p.starts_with("shardpacer batch ") && !p.ends_with(" list") => "\"$BATCH\"",
        p if p.starts_with("shardpacer attempt ") => "\"$ATTEMPT\"",
        _ => "",
    };
    format!("{path} {args}").trim_end().to_owned()
}

fn help(mut cmd: Command, path: &str, colour: bool) -> Command {
    let mut page = Page {
        content: String::new(),
        colour,
    };
    page.line(path, HEADING);
    if let Some(about) = cmd.get_about() {
        page.line(&about.to_string(), NOTE);
    }
    page.heading("Usage");
    page.line(
        cmd.render_usage().to_string().trim_start_matches("Usage: "),
        LITERAL,
    );
    let mut children: Vec<_> = cmd
        .get_subcommands()
        .filter(|c| !c.is_hide_set() && c.get_name() != "help")
        .collect();
    children.sort_by_key(|cmd| cmd.get_name());
    if !children.is_empty() {
        page.heading("Commands");
        let mut last = None;
        for (i, c) in children.iter().enumerate() {
            let letter = c.get_name().chars().next().unwrap();
            if last != Some(letter) {
                page.line(&letter.to_ascii_uppercase().to_string(), HEADING);
                last = Some(letter);
            }
            let next = children
                .get(i + 1)
                .is_some_and(|n| n.get_name().starts_with(letter));
            page.span(if next { "├─ " } else { "└─ " }, RULE);
            page.span(c.get_name(), COMMAND);
            page.line(
                &format!(
                    "  {}",
                    c.get_about().map(ToString::to_string).unwrap_or_default()
                ),
                NOTE,
            );
        }
    }
    for (positional, title) in [(true, "Arguments"), (false, "Options")] {
        let args: Vec<_> = cmd
            .get_arguments()
            .filter(|a| !a.is_hide_set() && a.is_positional() == positional)
            .collect();
        if args.is_empty() {
            continue;
        }
        page.heading(title);
        for a in args {
            let short = a.get_short().map(|s| format!("-{s}, ")).unwrap_or_default();
            page.span(
                &format!("{short}{a}"),
                if positional { COMMAND } else { OPTION },
            );
            page.line(
                &format!(
                    "  {}",
                    a.get_help().map(ToString::to_string).unwrap_or_default()
                ),
                NOTE,
            );
        }
    }
    page.heading("Prerequisites, effects and results");
    if path.starts_with("shardpacer clean") && path != "shardpacer clean status" {
        page.line("Preview lists matched, protected and unreachable data. --apply submits a durable cleanup job. Use clean status ID to follow each location.",NOTE);
    } else if let Some(about) = cmd.get_long_about().or_else(|| cmd.get_about()) {
        page.line(&about.to_string(), NOTE);
    }
    page.line("Use --server PATH or SHARDPACER_SERVER to select the controller. --json produces machine-readable output.",NOTE);
    page.line("0  Success    1  Test failure    2  Invalid or rejected request    3  Infrastructure or connection failure    4  Confirmed batch cancellation",LITERAL);
    page.heading("Examples");
    page.line(&example(path), LITERAL);
    let cmd = cmd.mut_subcommands(|sub| {
        let child = format!("{path} {}", sub.get_name());
        help(sub, &child, colour)
    });
    cmd.override_help(page.content)
}

pub(super) fn parse() -> Cli {
    let args: Vec<_> = std::env::args_os().collect();
    let mut cmd = Cli::command();
    let colour = std::env::var_os("NO_COLOR").is_none()
        && std::env::var_os("CI").is_none()
        && !args.iter().any(|a| a == "--no-color");
    if !colour {
        cmd = cmd.color(clap::ColorChoice::Never);
    }
    if args
        .iter()
        .any(|a| a == "--help" || a == "-h" || a == "help")
    {
        cmd.build();
        cmd = help(
            cmd,
            "shardpacer",
            colour
                && std::io::stdout().is_terminal()
                && std::env::var_os("TERM").is_none_or(|t| t != "dumb"),
        );
    }
    let mut matches = cmd.get_matches_from(args);
    Cli::from_arg_matches_mut(&mut matches).unwrap_or_else(|e| e.exit())
}
