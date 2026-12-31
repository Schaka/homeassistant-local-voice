//! One function for each subcommand of the command line.

use std::path::PathBuf;
use std::process::ExitCode;

use anyhow::{Context, Result};
use assistant_hub_base::env::Env;
use serde::Serialize;

use crate::cli::{Cli, Command, EvalCmd, Probe};
use crate::config::Config;
use crate::{probe, serve};

fn runtime_block<T>(f: impl Future<Output = Result<T>>) -> Result<T> {
    serve::runtime()?.block_on(f)
}

/// Runs the subcommand. No subcommand runs the server.
pub fn run(cli: Cli) -> ExitCode {
    let result = match cli.command.unwrap_or(Command::Serve) {
        Command::Serve => serve::serve(),
        Command::VerifyGguf { files } => {
            return if files.iter().all(|f| assistant_hub_base::gguf::check(f)) { ExitCode::SUCCESS } else { ExitCode::FAILURE };
        }
        Command::Healthcheck { addr } => runtime_block(probe::healthcheck(&addr)),
        Command::LlmEngine => runtime_block(print_llm_command()),
        Command::Eval { what } => return run_eval(what),
        Command::Probe { addr, what } => runtime_block(async {
            match what {
                Probe::Describe => probe::describe(&addr).await,
                Probe::Stt { wav } => probe::stt(&addr, &wav).await,
                Probe::Tts { text, out } => probe::tts(&addr, &text, &out).await,
                Probe::Llm { prompt, devices, key } => probe::llm(&addr, &prompt, devices, key.as_deref()).await,
            }
        }),
    };
    match result {
        Ok(()) => ExitCode::SUCCESS,
        Err(err) => {
            eprintln!("error: {err:#}");
            ExitCode::FAILURE
        }
    }
}

/// What `llm-command` prints for the scripts.
#[derive(Serialize)]
struct EngineCommand {
    engine: &'static str,
    reason: String,
    program: PathBuf,
    args: Vec<String>,
    env: Vec<(String, String)>,
    env_remove: Vec<String>,
    port: u16,
}

async fn print_llm_command() -> Result<()> {
    let cfg = Config::from_env(&Env::process())?;
    let llm_cfg = cfg.llm.context("no LLM is configured (LLM_HF_REPO or LLM_MODEL_FILENAME)")?;
    let mut setup = assistant_hub_llm::specs::setup(&llm_cfg);
    let (decision, spec) = setup.specs.plan(None).await;
    let command = EngineCommand {
        engine: decision.kind.label(),
        reason: decision.reason,
        program: spec.program,
        args: spec.args,
        env: spec.env,
        env_remove: spec.env_remove,
        port: llm_cfg.internal_port,
    };
    println!("{}", serde_json::to_string(&command)?);
    Ok(())
}

fn run_eval(what: EvalCmd) -> ExitCode {
    let result = match what {
        EvalCmd::Llm { fixture, addr, base_url, key, repeat, temperature, top_p, only, timeout, out } => runtime_block(async {
            let fx = assistant_hub_llm::eval::Fixture::load(&fixture)?;
            let opts = assistant_hub_llm::eval::RunOptions {
                base_url: base_url.unwrap_or_else(|| format!("http://{addr}/llm/v1")),
                key,
                repeat,
                temperature,
                top_p,
                only,
                timeout: std::time::Duration::from_secs(timeout),
            };
            let report = assistant_hub_llm::eval::run(&fx, &opts).await?;
            assistant_hub_llm::eval::print_summary(&report);
            if let Some(path) = out {
                std::fs::write(&path, serde_json::to_string_pretty(&report)?)?;
                println!("report: {}", path.display());
            }
            Ok(true)
        }),
        EvalCmd::Compare { a, b } => (|| {
            let read = |p: &PathBuf| -> Result<assistant_hub_llm::eval::Report> { Ok(serde_json::from_str(&std::fs::read_to_string(p)?)?) };
            let verdict = assistant_hub_llm::eval::compare(&read(&a)?, &read(&b)?, assistant_hub_llm::eval::Gate::default());
            for line in &verdict.lines {
                println!("{line}");
            }
            println!("{}", if verdict.pass { "B may replace A" } else { "B may not replace A" });
            Ok(verdict.pass)
        })(),
    };
    match result {
        Ok(true) => ExitCode::SUCCESS,
        Ok(false) => ExitCode::FAILURE,
        Err(err) => {
            eprintln!("error: {err:#}");
            ExitCode::FAILURE
        }
    }
}
