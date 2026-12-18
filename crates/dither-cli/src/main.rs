//! dither-forge-cli: the dither-core engine from the command line, for scripts and agents.
//!
//! Exit codes: 0 success, 1 at least one file failed, 2 bad usage (nothing was processed).
//! Results go to stdout (JSON with `--json`); notes and errors go to stderr.

mod args;
mod config;
mod help;
mod list;
mod lut;
mod process;

use std::process::ExitCode;

/// Why a command stopped.
pub enum Failure {
    /// Wrong arguments: shown with a pointer to the help, exit code 2.
    Usage(String),
    /// Work that was attempted and failed, exit code 1.
    Run(String),
}

pub type Res<T> = Result<T, Failure>;

pub fn usage<T>(msg: impl Into<String>) -> Res<T> {
    Err(Failure::Usage(msg.into()))
}

fn main() -> ExitCode {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let wants_help = args.len() > 1 && args[1..].iter().any(|a| a == "-h" || a == "--help");
    let result = match args.first().map(String::as_str) {
        Some(cmd) if wants_help => help::show(Some(cmd)).map(|()| true),
        None | Some("-h" | "--help") => {
            print!("{}", help::overview());
            Ok(true)
        }
        Some("help") => help::show(args.get(1).map(String::as_str)).map(|()| true),
        Some("-V" | "--version") => {
            println!("dither-forge-cli {}", env!("CARGO_PKG_VERSION"));
            Ok(true)
        }
        Some("process") => process::run(&args[1..]),
        Some("export-lut") => lut::run(&args[1..]).map(|()| true),
        Some("list") => list::run(&args[1..]).map(|()| true),
        Some("defaults") => list::defaults(&args[1..]).map(|()| true),
        Some("show") => list::show(&args[1..]).map(|()| true),
        Some(other) => usage(format!("unknown command «{other}»")),
    };
    match result {
        Ok(true) => ExitCode::SUCCESS,
        Ok(false) => ExitCode::from(1),
        Err(Failure::Run(m)) => {
            eprintln!("error: {m}");
            ExitCode::from(1)
        }
        Err(Failure::Usage(m)) => {
            eprintln!("error: {m}\nRun `dither-forge-cli help` for usage.");
            ExitCode::from(2)
        }
    }
}
