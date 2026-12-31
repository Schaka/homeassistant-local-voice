//! assistant-hub: one server on one port for a local Home Assistant voice setup.
//!
//! It serves Wyoming STT and TTS, proxies llama-server under `/llm`, offers MCP
//! tools on `/mcp`, and answers web and YouTube searches. The native engines
//! (audiocpp_server, llama-server) run as child processes on 127.0.0.1.
//!
//! This package composes the crates of `crates/` into the program.

#![cfg_attr(not(test), deny(clippy::too_many_lines))]

pub mod cli;
mod commands;
mod config;
mod probe;
mod serve;
mod server;

pub use commands::run;
