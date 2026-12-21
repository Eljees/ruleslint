use std::process::ExitCode;

use clap::Parser;
use colored::Colorize;

use ruleslint::cli::Cli;

fn main() -> ExitCode {
    let cli = Cli::parse();
    match ruleslint::run(cli) {
        Ok(code) => ExitCode::from(code as u8),
        Err(err) => {
            eprintln!("{} {err}", "error:".red().bold());
            ExitCode::from(2)
        }
    }
}
