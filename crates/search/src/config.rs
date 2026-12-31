//! The variables of web search and YouTube search. `docs/configuration.md` lists them.

use std::path::PathBuf;

use anyhow::Result;
use assistant_hub_base::env::Env;

#[derive(Debug, Clone)]
pub struct SearchConfig {
    pub language: String,
    pub python_paths: Vec<PathBuf>,
    pub settings_path: PathBuf,
}

#[derive(Debug, Clone)]
pub struct YoutubeConfig {
    pub language: String,
    pub region: String,
    pub client_version: String,
}

impl SearchConfig {
    /// None unless `SEARCH_ENABLED=on`.
    pub fn from_env(env: &Env) -> Result<Option<Self>> {
        if !env.on_off("SEARCH_ENABLED", false)? {
            return Ok(None);
        }
        let paths = env.var_or("SEARXNG_PYTHONPATH", "/opt/searxng/src:/opt/searxng/lib");
        Ok(Some(Self {
            // SEARCH_LANGUAGE may be set to an empty value on purpose (all languages).
            language: env.raw("SEARCH_LANGUAGE").unwrap_or("en").to_owned(),
            python_paths: std::env::split_paths(&paths).collect(),
            settings_path: PathBuf::from("/tmp/searxng-settings.yml"),
        }))
    }
}

impl YoutubeConfig {
    /// None with `YOUTUBE_ENABLED=off`.
    pub fn from_env(env: &Env) -> Result<Option<Self>> {
        if !env.on_off("YOUTUBE_ENABLED", true)? {
            return Ok(None);
        }
        Ok(Some(Self {
            language: env.var_or("YOUTUBE_LANGUAGE", "en"),
            region: env.var_or("YOUTUBE_REGION", "DE"),
            client_version: env.var_or("YOUTUBE_CLIENT_VERSION", "2.20261030.00.00"),
        }))
    }
}
