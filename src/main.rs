use std::process::ExitCode;

use clap::Parser;

fn main() -> ExitCode {
    assistant_hub::run(assistant_hub::cli::Cli::parse())
}
