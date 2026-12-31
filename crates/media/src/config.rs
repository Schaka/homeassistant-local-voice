//! The variables of Jellyfin and of the media index. `docs/configuration.md` lists them.

use std::path::PathBuf;

use anyhow::{Result, bail};
use assistant_hub_base::env::Env;

use crate::{Gate, MediaConfig};

#[derive(Clone)]
pub struct JellyfinConfig {
    pub url: String,
    pub api_key: String,
    /// The user whose "next up" list counts. A request can name another one.
    pub user: String,
}

// The API key stays out of debug output.
impl std::fmt::Debug for JellyfinConfig {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("JellyfinConfig").field("url", &self.url).field("user", &self.user).finish_non_exhaustive()
    }
}

impl JellyfinConfig {
    /// None without `JELLYFIN_URL` and `JELLYFIN_API_KEY`.
    pub fn from_env(env: &Env) -> Result<Option<Self>> {
        let (Some(url), Some(api_key)) = (env.var("JELLYFIN_URL"), env.var("JELLYFIN_API_KEY")) else {
            return Ok(None);
        };
        let Some(user) = env.var("JELLYFIN_USER") else {
            bail!("set JELLYFIN_USER (the Jellyfin user whose next episodes count)");
        };
        Ok(Some(Self { url, api_key, user }))
    }
}

impl MediaConfig {
    /// None unless `MEDIA_INDEX=on`.
    pub fn from_env(env: &Env) -> Result<Option<MediaConfig>> {
        if !env.on_off("MEDIA_INDEX", false)? {
            return Ok(None);
        }
        if env.var("JELLYFIN_URL").is_none() || env.var("JELLYFIN_API_KEY").is_none() {
            bail!("MEDIA_INDEX=on needs JELLYFIN_URL and JELLYFIN_API_KEY");
        }
        let cores = std::thread::available_parallelism().map_or(2, |n| n.get());
        let gate = Gate::default();
        let dims: usize = env.parse_num("EMBED_DIMS", 512)?;
        if !(64..=768).contains(&dims) {
            bail!("EMBED_DIMS={dims} must be between 64 and 768");
        }
        Ok(Some(Self {
            lib_llama: PathBuf::from(env.var_or("LLAMA_LIB", "/opt/llama.cpp/libllama.so")),
            model: PathBuf::from(env.var_or("EMBED_MODEL", "/models/llm/embed/embeddinggemma-2-Q8_0.gguf")),
            model_url: env.var_or("EMBED_MODEL_URL", "https://huggingface.co/ggml-org/embeddinggemma-2-GGUF/resolve/main/embeddinggemma-2-Q8_0.gguf"),
            dims,
            threads: env.parse_num("EMBED_THREADS", i32::try_from(cores.min(4)).unwrap_or(4))?,
            dir: PathBuf::from(env.var_or("MEDIA_INDEX_DIR", "/models/llm/media-index")),
            episodes: env.on_off("MEDIA_INDEX_EPISODES", true)?,
            gate: Gate { min_score: env.parse_num("MEDIA_MIN_SCORE", gate.min_score)?, min_margin: env.parse_num("MEDIA_MIN_MARGIN", gate.min_margin)? },
        }))
    }
}
