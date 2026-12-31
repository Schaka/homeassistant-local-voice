//! Speech in and out: STT, its cleanup, TTS and the Wyoming protocol that
//! serves them to Home Assistant.

#![cfg_attr(not(test), deny(clippy::too_many_lines))]

pub mod config;
pub mod denoise;
pub mod stt;
pub mod tts;
pub mod wyoming;
