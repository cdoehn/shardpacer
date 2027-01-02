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
        "shardpacer batch rerun-failed" => r#""$BATCH" --repo ."#,
        "shardpacer test" => "list --repo . --snapshot WORKTREE --env python3",
        "shardpacer test list" => "--adapter ctest --repo . --snapshot HEAD --env native",
        "shardpacer batch submit" => {
            "--repo . --snapshot WORKTREE --env python3 --all --priority 5"
        }
        "shardpacer batch save-profile" => "\"$BATCH\" local-tests",
        "shardpacer batch profile" => "local-tests",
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

// Keep common positional names and repeated filters consistent across pages.
// A description on a specific command always takes precedence.
fn description(path: &str, arg: &clap::Arg) -> String {
    if let Some(text) = arg.get_help() {
        return text.to_string();
    }
    match (path, arg.get_id().as_str()) {
        ("shardpacer runner add", "host") => "Choose a unique runner name.",
        ("shardpacer clean status", "id") => "Use the cleanup ID returned by --apply.",
        (_, "id") => "Use the calibration ID from calibration list.",
        (_, "host") => "Name of a registered runner.",
        (_, "batch") => "Batch ID returned by batch submit.",
        (_, "attempt") => "Attempt ID from batch attempts.",
        (_, "artifact") => "SHA-256 digest from attempt artifacts.",
        (_, "priority") => {
            "Signed integer priority. Higher values receive the next available slots first."
        }
        (_, "slots") => "Positive limit on concurrent workers on this runner.",
        (_, "key") => "Setting name from config list.",
        (_, "value") => "New value for the selected setting.",
        (_, "repo") => "Identify the code source by its local repository path.",
        (_, "runner") => "Select a registered runner by name.",
        (_, "test") => "Match one exact test ID or adapter selector.",
        (_, "worker") => "Restrict the change to a worker ID on this runner.",
        _ => return String::new(),
    }
    .to_owned()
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
            page.line(&format!("  {}", description(path, a)), NOTE);
        }
    }
    page.heading("Prerequisites, effects and results");
    let contract = match path {
        "shardpacer monitor" => {
            "Use Tab or b/t/r/h for Batches, Tests, Runners and History. Enter opens details, x toggles raw values and Esc returns. In Batches press d to load or refresh a diagnosis snapshot. In Tests use / to search, s to sort, f for status, u for runner, m for minimum seconds, v for columns and 1/2/0 for Running/Failed/All. In Runners use s to sort, a to include removed hosts and d for the controller database. Press ? for shortcuts or q to quit. Use status --json for automation."
        }
        "shardpacer status" => {
            "Read a snapshot with one local finish estimate per batch. Disk space uses decimal units and memory uses binary units. Use --json for exact values."
        }
        "shardpacer runner check" => {
            "Check the registered runner and shared SSH capacity. Runtime and probe rejections are counted separately. Warnings leave SSH settings and worker limits unchanged. Any preflight option runs a separate check in the standard sandbox without tests or registration changes. A nested user namespace is optional. Programs, library cache entries and the Python launcher are checked for presence only. Missing or unknown required items return exit 1. The sandbox probe has an 8 s limit and the SSH exchange a 15 s limit. Older runners require an upgrade for preflight."
        }
        "shardpacer clean status" => {
            "Read the accepted order ID and each location's durable progress. An unreachable runner can resume later."
        }
        "shardpacer clean database" => {
            "Preview with --all or --runner NAME. --apply queues maintenance for idle databases. VACUUM needs temporary free space and blocks new writes. Results, timings and receipts remain intact. Track with clean status ID."
        }
        "shardpacer clean reset" => {
            "The controller and registered runners must be idle. Preview examines managed state. With --all --apply the controller creates a fresh generation after the runners confirm completion."
        }
        p if p.starts_with("shardpacer clean") => {
            "Preview lists matched, protected and unreachable data. --apply submits a durable cleanup job. Use clean status ID to follow each location."
        }
        "shardpacer batch save-profile" => {
            "Wait for exit code 0. Choose a new controller-local name. Adapter, environment reference, Git options, single-session mode and batch-wide no-retry are saved. Supply the repository, snapshot and selection again."
        }
        "shardpacer batch profile" => {
            "Use --profile NAME with test list or batch submit. Profiles store references to runner environments. Their tools are checked again on every new request."
        }
        "shardpacer batch submit" => {
            "The selected tests must collect successfully. With --single-session, Gradle JVM and local Android JVM methods run in one Gradle invocation on one runner, including selections across tasks. On acceptance stdout contains the batch ID. Retry a lost reply using the same --request-id and inputs."
        }
        "shardpacer batch results" => {
            "Read reason for each confirmed result. Use batch attempts for the diagnosis and logs of individual attempts."
        }
        "shardpacer batch rerun-failed" => {
            "Preview confirmed failed tests in collection order. A changed snapshot, incomplete results or an inseparable selection blocks submission. The runner environment is checked at submission. Upgrading the pytest adapter can change it. Use --submit and a fresh --request-id for a new batch. Use the same key to recover a lost reply. No automatic retries."
        }
        "shardpacer batch diagnose" => {
            "Read confirmed failures, including earlier infrastructure incidents. Running batches are partial. Cleaned details are unavailable. Runner counts do not prove a runner fault. Each group can show a test name without parameters. JVM groups can include the Gradle task and a reported exception or assertion, for example ImageTest.tinyImage and UnsupportedOperationException. Use --json for IDs and attempt logs for evidence. For empty logs use shardpacer --json attempt show ATTEMPT."
        }
        "shardpacer batch attempts" => {
            "Read diagnosis for each failed attempt. The infrastructure_failures summary groups matching failures and lists the runners involved. An ENOSPC code alone cannot identify a full disk. Use attempt logs for captured output. For empty logs use shardpacer --json attempt show ATTEMPT."
        }
        "shardpacer test list" => {
            "List the exact selectors before submission. For Vitest or Jest, select a complete file by its exact relative path. For Go, select whole packages by import path. TestMain and dynamic subtests run together. For gradle-jvm use a named profile with gradle-jvm.json. Keep the task prefix in selectors such as :core:test#example.ParserTest.acceptsInput. For Cargo and CTest, --json includes timing.native for discovery and build costs. An empty CTest registry returns 0 with a diagnosis. Check the build definitions and configure_preset. Submitting an empty selection returns 2."
        }
        "shardpacer batch show" => {
            "Check batch results for individual reasons. In timing.learning, compare marked_attempts with new_pairs at confirmation. Missing evidence leaves the gain unknown. junit_reported_zero counts measured zero times from JUnit."
        }
        "shardpacer timing list" => {
            "measured_series_sample shows learning eligibility. sample_reason describes the original receipt where known. A duration of 0 s from a JUnit report is measured. An unknown duration has no measured value."
        }
        "shardpacer batch wait" | "shardpacer batch cancel" => {
            "The first durable batch outcome determines the exit code. A second client can wait again using the same batch ID. If Flutter finds no runnable VM cases in any selected file, the batch returns 2 with a diagnosis."
        }
        "shardpacer attempt logs" => {
            "Read confirmed stdout and stderr. When both are empty, use shardpacer --json attempt show ATTEMPT for the stored result. With --json, inspect log hashes and sizes."
        }
        "shardpacer artifact get" => {
            "Write the verified artifact bytes to --output FILE. The file is published after the checksum and length match."
        }
        "shardpacer config"
        | "shardpacer config list"
        | "shardpacer config get"
        | "shardpacer config set" => {
            "Use --runner HOST to address the registered host's slots or min_free_bytes setting."
        }
        "shardpacer server stop" => {
            "Save pending SSH statistics before shutdown. If a database write fails, resolve the error and retry while the controller is still running."
        }
        "shardpacer server start" => {
            "Start the controller in the background using the selected local socket and state directory."
        }
        "shardpacer timing remeasure" => {
            "The next eligible batch can supply a new measurement of this test on the selected runner."
        }
        _ => "This command uses the selected local controller.",
    };
    page.line(contract, NOTE);
    if path == "shardpacer batch show" {
        page.line("For CTest and Cargo, timing.native_runners includes discovery, configure, build and execution calls per runner. Cargo build counts workspace --no-run invocations. Check missing_reports. Compare last_result_ns with cumulative work. Parallel calls overlap and each shared command counts once.",NOTE);
        page.line("For --single-session, timing.single_sessions lists each runner and grant. Compare execution.total_ns with elapsed_ns from grant to last required result. wait_ns is time before the grant. Missing or incompatible timestamps leave the affected interval unknown.", NOTE);
    }
    if matches!(path, "shardpacer batch show" | "shardpacer batch wait") {
        page.line("Read diagnosis for batch-wide hints after completion, including repeated Maven failures and Gradle wrapper downloads. Check environment errors before changing pytest session boundaries.", NOTE);
    }
    page.line("0  Success    1  Test failure    2  Invalid or rejected request    3  Infrastructure or connection failure    4  Confirmed batch cancellation",LITERAL);
    page.heading("Examples");
    page.line(&example(path), LITERAL);
    let cmd = cmd.mut_subcommands(|sub| {
        let child = format!("{path} {}", sub.get_name());
        help(sub, &child, colour)
    });
    cmd.override_help(page.content)
}

pub(super) fn parse(args: Vec<std::ffi::OsString>) -> Cli {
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

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn diagnostic_help_examples_match_the_readme_and_cli_parser() {
        let section = include_str!("../../README.md")
            .split_once("### Diagnose a batch or empty test list")
            .unwrap()
            .1;
        let examples = section
            .split_once("```bash\n")
            .unwrap()
            .1
            .split_once("\n```")
            .unwrap()
            .0;
        let commands = [
            "batch results",
            "batch attempts",
            "batch diagnose",
            "batch show",
            "batch wait",
            "test list",
        ];
        assert_eq!(examples.lines().count(), commands.len());
        for command in commands {
            let line = example(&format!("shardpacer {command}"));
            assert!(examples.lines().any(|e| e == line), "{line}");
            Cli::command()
                .try_get_matches_from(line.split_whitespace().map(|arg| arg.trim_matches('"')))
                .unwrap_or_else(|e| panic!("{line}: {e}"));
        }
    }

    #[test]
    fn all_public_help_examples_parse_including_the_required_arguments() {
        let mut root = Cli::command();
        root.build();
        let mut pending = vec![(String::from("shardpacer"), &root)];
        while let Some((path, cmd)) = pending.pop() {
            let readme = include_str!("../../README.md");
            let heading = format!("#### `{path}`\n");
            let section = readme
                .split_once(&heading)
                .unwrap_or_else(|| panic!("missing {path}"))
                .1
                .split("\n#### ")
                .next()
                .unwrap();
            let examples = section
                .split_once("```sh\n")
                .unwrap()
                .1
                .split("\n```")
                .next()
                .unwrap();
            for line in examples.lines() {
                assert!(line.starts_with(&path), "{line}");
                let result = root
                    .clone()
                    .try_get_matches_from(line.split_whitespace().map(|arg| arg.trim_matches('"')));
                if line.ends_with(" --help") {
                    let display = result.unwrap_err();
                    assert_eq!(
                        display.kind(),
                        clap::error::ErrorKind::DisplayHelp,
                        "{line}"
                    );
                } else {
                    result.unwrap_or_else(|e| panic!("{line}: {e}"));
                }
            }
            for arg in cmd.get_arguments().filter(|a| !a.is_hide_set()) {
                assert!(
                    !description(&path, arg).trim().is_empty(),
                    "missing {path} {arg}"
                );
            }
            let invocation = example(&path);
            root.clone()
                .try_get_matches_from(invocation.split_whitespace())
                .unwrap_or_else(|e| panic!("{invocation}: {e}"));
            for child in cmd
                .get_subcommands()
                .filter(|c| !c.is_hide_set() && c.get_name() != "help")
            {
                pending.push((format!("{path} {}", child.get_name()), child));
            }
        }
    }
}
