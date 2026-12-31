//! The command line: every subcommand and its arguments.

use std::path::PathBuf;

use clap::{Parser, Subcommand};

#[derive(Parser)]
#[command(version, about)]
pub struct Cli {
    #[command(subcommand)]
    pub command: Option<Command>,
}

#[derive(Subcommand)]
pub enum Command {
    /// Run the server (the default).
    Serve,
    /// Check GGUF model files for truncation.
    VerifyGguf { files: Vec<PathBuf> },
    /// Exit 0 if the server on ADDR answers GET /health.
    Healthcheck {
        #[arg(long, default_value = "127.0.0.1:10300")]
        addr: String,
    },
    /// Print the command line of the LLM engine for the current environment
    /// as JSON, and prepare its files (chat template, cache folder). Scripts
    /// use it to start the engine exactly as the server does.
    #[command(name = "llm-command")]
    LlmEngine,
    /// Evaluate a conversation agent with Home Assistant style questions.
    Eval {
        #[command(subcommand)]
        what: EvalCmd,
    },
    /// Talk to a running server.
    Probe {
        #[arg(long, default_value = "127.0.0.1:10300")]
        addr: String,
        #[command(subcommand)]
        what: Probe,
    },
}

#[derive(Subcommand)]
pub enum EvalCmd {
    /// Ask the questions of a fixture and score the answers.
    Llm {
        /// The questions: `assist` (crates/llm/src/assist.json), `home-assistant`
        /// (crates/llm/src/assist-ha.json) or the path of a fixture file.
        #[arg(long, default_value = "assist")]
        fixture: String,
        /// The hub. The questions go to http://ADDR/llm/v1.
        #[arg(long, default_value = "127.0.0.1:10300")]
        addr: String,
        /// An OpenAI compatible /v1 URL instead of the hub, for example an
        /// engine on its own port.
        #[arg(long)]
        base_url: Option<String>,
        /// Bearer token. Only needed with LLM_API_KEY.
        #[arg(long)]
        key: Option<String>,
        /// Times to ask each question.
        #[arg(long, default_value_t = 3)]
        repeat: usize,
        /// The values that Home Assistant sends. Set the ones of the model.
        #[arg(long, default_value_t = 0.7)]
        temperature: f64,
        #[arg(long, default_value_t = 1.0)]
        top_p: f64,
        /// Ask only these question ids.
        #[arg(long)]
        only: Vec<String>,
        /// Seconds to wait for one answer.
        #[arg(long, default_value_t = 300)]
        timeout: u64,
        /// Write the full report as JSON.
        #[arg(long)]
        out: Option<PathBuf>,
    },
    /// Decide whether engine B may replace engine A: it must answer as well
    /// and be faster. Exit code 1 if not.
    Compare { a: PathBuf, b: PathBuf },
}

#[derive(Subcommand)]
pub enum Probe {
    /// Print the Wyoming info.
    Describe,
    /// Transcribe a WAV file.
    Stt { wav: PathBuf },
    /// Synthesize TEXT into a WAV file.
    Tts { text: String, out: PathBuf },
    /// Send one chat request with a Home Assistant style tool to /llm/v1 and
    /// print the reply, the tool calls and the speed.
    Llm {
        prompt: String,
        /// Extra fake entities (about 40 tokens each), so the prompt is as
        /// long as a real Assist prompt. 100 gives about 4,000 tokens.
        #[arg(long, default_value_t = 0)]
        devices: usize,
        /// Bearer token. Only needed with LLM_API_KEY.
        #[arg(long)]
        key: Option<String>,
    },
}
