//! What every other crate may use: environment variables, names and text, PCM
//! audio, GGUF files and the one lock of the GPU.

#![cfg_attr(not(test), deny(clippy::too_many_lines))]

pub mod audio;
pub mod env;
pub mod gguf;
pub mod gpu;
pub mod text;
