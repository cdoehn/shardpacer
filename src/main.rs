mod cli;
mod presentation;
mod tui;

fn main() -> std::process::ExitCode {
    let args: Vec<_> = std::env::args_os().collect();
    if let [_, cmd, state] = args.as_slice()
        && cmd == "runner-writer"
    {
        return match shardpacer::runner::writer::serve(std::path::Path::new(state)) {
            Ok(()) => std::process::ExitCode::SUCCESS,
            Err(e) => {
                eprintln!("runner writer {e}");
                std::process::ExitCode::FAILURE
            }
        };
    }
    cli::execute()
}
