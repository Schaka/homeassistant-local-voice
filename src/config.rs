//! The whole configuration of the hub: its own variables and the configuration
//! of each crate. `docs/configuration.md` lists all variables.

use std::net::{IpAddr, SocketAddr};
use std::path::PathBuf;

use anyhow::{Context, Result};
use assistant_hub_base::env::Env;
use assistant_hub_llm::config::LlmConfig;
use assistant_hub_media::MediaConfig;
use assistant_hub_media::config::JellyfinConfig;
use assistant_hub_search::config::{SearchConfig, YoutubeConfig};
use assistant_hub_speech::config::{SttConfig, TtsConfig};

#[derive(Debug, Clone)]
pub(crate) struct Config {
    pub listen: SocketAddr,
    /// llama-server binary. It also lists the Vulkan GPUs at start (gpu.rs).
    pub llama_server: PathBuf,
    pub stt: SttConfig,
    pub tts: TtsConfig,
    pub llm: Option<LlmConfig>,
    pub search: Option<SearchConfig>,
    pub youtube: Option<YoutubeConfig>,
    pub jellyfin: Option<JellyfinConfig>,
    pub media: Option<MediaConfig>,
}

impl Config {
    pub(crate) fn from_env(env: &Env) -> Result<Self> {
        let bind: IpAddr = env.var_or("BIND_ADDRESS", "0.0.0.0").parse().context("invalid BIND_ADDRESS")?;
        Ok(Self {
            listen: SocketAddr::new(bind, env.parse_num("PORT", 10300u16)?),
            llama_server: PathBuf::from(env.var_or("LLAMA_SERVER", "/opt/llama.cpp/llama-server")),
            stt: SttConfig::from_env(env)?,
            tts: TtsConfig::from_env(env)?,
            llm: LlmConfig::from_env(env)?,
            search: SearchConfig::from_env(env)?,
            youtube: YoutubeConfig::from_env(env)?,
            jellyfin: JellyfinConfig::from_env(env)?,
            media: MediaConfig::from_env(env)?,
        })
    }
}
