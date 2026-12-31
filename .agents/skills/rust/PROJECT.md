# The Rust rules in this repository

`SKILL.md` in this folder holds the rules. This file names what belongs to this repository: the crates, the home of each rule and one example of each form.

## The crates

The repository is a Cargo workspace in edition 2024. The package of the root, `assistant-hub`, composes the crates into the program. Each other crate is one responsibility, in `crates/NAME`, with the package name `assistant-hub-NAME`. `tests/crate_order.rs` holds which crate can use which, and `docs/architecture.md` shows that table. A crate from outside is named once, in `[workspace.dependencies]` of `Cargo.toml`. The lint tables are `[workspace.lints]` in `Cargo.toml`, and `clippy.toml` holds what tests can do.

The package names start with `assistant-hub`, because `RUST_LOG=assistant_hub=debug` matches the start of a log target.

## Homes

| Question | Home |
|---|---|
| Reading an environment variable | `Env` in `crates/base/src/env.rs`. No other code reads the environment for settings. |
| The settings of one part | `config.rs` of its crate. `src/config.rs` only composes them. |
| Starting, watching and stopping an engine | `crates/supervisor` |
| A GGUF file, PCM and WAV, the GPU lock, matching of spoken names | `gguf.rs`, `audio.rs`, `gpu.rs` and `text.rs` in `crates/base` |
| Reading and rewriting chat bodies | `crates/llm/src/chat_body.rs` |
| A fake llama-server and test files for the engines | `crates/testing` |

## Examples of each form

- Enums in place of strings: `EngineChoice`, `Family` and `Ctx` in `crates/llm/src/config.rs`.
- A pure decision with a table test: `crates/llm/src/engine.rs`.
- A typed struct for our own output: `Health` in `src/server.rs`.
- A poisoned lock that does not stop the program: `crates/media/src/embed.rs`.
- A child process with a time limit: `list_devices` in `crates/base/src/gpu.rs`.
- A test that hands in settings: `Env::of` in the tests of `crates/speech/src/config.rs`.

## What holds for this repository alone

- `serde_json::Value` and `json!` belong to the protocols of other programs: OpenAI chat bodies, Wyoming events, MCP, Jellyfin, YouTube and audiocpp. An answer in a format of our own is a struct.
- A read of a nested field of such a value is `value.pointer("/a/b")`, which gives `None` for a missing part.
- The bindings of llama.cpp come from `crates/media/build.rs`. Their module expects the lints that generated code fails.
- A test helper crate or a test file can expect `unwrap_used` and `indexing_slicing` for the whole file, with a reason.

These places differ from `SKILL.md` on purpose:

- The lock of the media index is not recovered after a panic. A half-written index must not pick what plays. Until a restart, `/media/search` answers 503 and the Jellyfin search runs without the index.
- The descriptions of the tools in `crates/search/src/mcp.rs` and `crates/llm/src/defer.rs`, and the paragraph that `defer.rs` adds to the system message, are strings in Rust. Each stands beside the code that builds its request.
- `crates/base/src/gpu.rs` finds the signs of a dead GPU in the text of an error. The native engines report it in no other way.
- `llama-server --list-devices` and `--cache-list` start no program of their own, so their time limit stops the one process. `list_devices` in `crates/base/src/gpu.rs` and `is_cached` in `crates/llm/src/lib.rs` hold the two limits, because one caller blocks and the other is async.
