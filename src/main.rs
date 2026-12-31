#![cfg_attr(not(test), deny(clippy::too_many_lines))]

use std::process::ExitCode;

use clap::Parser;

fn main() -> ExitCode {
    assistant_hub::run(assistant_hub::cli::Cli::parse())
}
