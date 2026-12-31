//! Runs the server: picks the devices, starts the engines, serves the one port
//! and stops everything in order.

use std::sync::Arc;
use std::time::Duration;

use anyhow::{Context, Result};
use assistant_hub_base::env::Env;
use assistant_hub_llm::config::{LlmConfig, LlmSource};
use assistant_hub_llm::proxy::LlmProxy;
use assistant_hub_llm::slots::SlotCache;
use assistant_hub_media::jellyfin::Jellyfin;
use assistant_hub_media::{MediaConfig, MediaIndex};
use assistant_hub_search::config::SearchConfig;
use assistant_hub_search::search::SearchBackend;
use assistant_hub_speech::config::{SttConfig, TtsBackend};
use tokio::signal::unix::{SignalKind, signal};
use tokio::task::JoinHandle;
use tokio_util::sync::CancellationToken;

use crate::config::Config;
use crate::server;

/// Log timestamps in local time, as RFC 3339 with microseconds.
struct LocalTime;

impl tracing_subscriber::fmt::time::FormatTime for LocalTime {
    fn format_time(&self, w: &mut tracing_subscriber::fmt::format::Writer<'_>) -> std::fmt::Result {
        write!(w, "{}", jiff::ZonedDateTime::now().strftime("%Y-%m-%dT%H:%M:%S%.6f%:z"))
    }
}

fn init_logging() {
    tracing_subscriber::fmt()
        .with_env_filter(tracing_subscriber::EnvFilter::try_from_default_env().unwrap_or_else(|_| tracing_subscriber::EnvFilter::new("info")))
        .with_target(false)
        .with_timer(LocalTime)
        .with_ansi(std::io::IsTerminal::is_terminal(&std::io::stdout()))
        .init();
}

pub(crate) fn runtime() -> Result<tokio::runtime::Runtime> {
    Ok(tokio::runtime::Builder::new_multi_thread().enable_all().build()?)
}

pub(crate) fn serve() -> Result<()> {
    init_logging();
    let mut cfg = Config::from_env(&Env::process())?;
    choose_speech_devices(&mut cfg);

    // Reject a truncated model before it reaches a native loader.
    let mut models = vec![cfg.stt.model.clone(), cfg.tts.dir.join(&cfg.tts.model_filename)];
    if let Some(llm) = &cfg.llm
        && let LlmSource::File(path) = &llm.source
    {
        models.push(path.clone());
    }
    if !models.iter().all(|m| assistant_hub_base::gguf::check(m)) {
        anyhow::bail!("a model file failed the integrity check (see above), refusing to start");
    }

    // Environment for the native libraries. Set here, before the runtime
    // starts any thread, because changing the environment is not thread-safe.
    let mut env_vars = vec![("PARAKEET_DEVICE", cfg.stt.device.clone().unwrap_or_default())];
    if let Some(search) = &cfg.search {
        env_vars.push(assistant_hub_search::search::prepare(search)?);
    }
    for (key, value) in env_vars {
        // SAFETY: no other thread exists yet (the tokio runtime starts below).
        unsafe { std::env::set_var(key, value) };
    }

    let gpu_lost = runtime()?.block_on(run(cfg))?;
    if gpu_lost {
        anyhow::bail!("GPU lost, exiting so that the container restarts");
    }
    Ok(())
}

/// Picks the devices for STT and TTS. Settings that the user made stay as
/// they are. Without a Vulkan GPU, both run on the CPU: llvmpipe is no option,
/// because ggml does not use it, and audio.cpp fails on a missing Vulkan device.
fn choose_speech_devices(cfg: &mut Config) {
    let gpus = assistant_hub_base::gpu::vulkan_devices(&cfg.llama_server);
    let on_gpu = !gpus.is_empty();
    if on_gpu {
        tracing::info!("Vulkan GPUs: {}", gpus.join(", "));
    } else {
        tracing::info!("no Vulkan GPU found, STT and TTS run on the CPU");
    }
    if cfg.stt.device.is_none() {
        cfg.stt.device = Some(gpus.first().cloned().unwrap_or_else(|| "cpu".to_owned()));
    }
    if cfg.tts.backend == TtsBackend::Auto {
        cfg.tts.backend = if on_gpu { TtsBackend::Vulkan } else { TtsBackend::Cpu };
    }
    if cfg.tts.threads.is_none() {
        let cores = std::thread::available_parallelism().map_or(2, |n| n.get());
        let threads = if cfg.tts.backend == TtsBackend::Cpu { cores.min(8) } else { 2 };
        cfg.tts.threads = Some(u32::try_from(threads).unwrap_or(2));
    }
    tracing::info!("STT device {}, TTS backend {} with {} threads", cfg.stt.device.as_deref().unwrap_or(""), cfg.tts.backend.name(), cfg.tts.threads.unwrap_or(2));
}

/// Runs until SIGTERM or SIGINT. Returns true if it stopped because the GPU
/// was lost.
async fn run(cfg: Config) -> Result<bool> {
    let children = CancellationToken::new();
    let shutdown = CancellationToken::new();
    let gpu_lost = CancellationToken::new();
    let mut supervised = Vec::new();
    // choose_speech_devices sets both before run.
    let stt_on_gpu = cfg.stt.device.as_deref().is_some_and(|device| !device.eq_ignore_ascii_case("cpu"));
    let tts_on_gpu = cfg.tts.backend == TtsBackend::Vulkan;

    // TTS engine.
    supervised.push(assistant_hub_supervisor::spawn(assistant_hub_speech::tts::child_spec(&cfg.tts)?, children.clone()));
    let tts: Arc<dyn assistant_hub_speech::tts::TextToSpeech> = Arc::new(assistant_hub_speech::tts::AudioCpp::new(&cfg.tts)?);

    let llm = match &cfg.llm {
        Some(llm_cfg) => Some(start_llm(llm_cfg, &children, &shutdown, &mut supervised)?),
        None => None,
    };
    let (llm_proxy, slot_cache) = match llm {
        Some((proxy, cache)) => (Some(proxy), cache),
        None => (None, None),
    };
    let stt = load_stt(&cfg.stt).await?;
    let denoise = load_denoise(&cfg.stt).await?;
    let web_search = load_search(cfg.search.clone()).await?;

    let youtube = match cfg.youtube.clone() {
        Some(y) => Some(Arc::new(assistant_hub_search::youtube::YouTube::new(y)?)),
        None => None,
    };
    let jellyfin = match cfg.jellyfin.clone() {
        Some(j) => Some(Arc::new(assistant_hub_media::jellyfin::Jellyfin::new(j)?)),
        None => None,
    };
    let media = start_media(cfg.media.clone(), jellyfin.as_ref(), &shutdown);

    let voice = Arc::new(assistant_hub_speech::wyoming::Voice {
        stt,
        denoise,
        tts,
        gpu: assistant_hub_base::gpu::Gpu::new(gpu_lost.clone(), stt_on_gpu, tts_on_gpu),
        info: assistant_hub_speech::wyoming::info(&cfg.stt.model_name, &cfg.tts.voice_id, &cfg.tts.languages_bcp),
        debug_dir: cfg.stt.debug_dir.clone(),
    });
    let state =
        Arc::new(server::AppState { voice, llm: llm_proxy, tools: assistant_hub_search::mcp::Tools { web_search: web_search.clone() }, web_search, youtube, jellyfin, media });

    let listener = tokio::net::TcpListener::bind(cfg.listen).await.with_context(|| format!("cannot listen on {}", cfg.listen))?;
    tracing::info!("assistant-hub {} listening on {}", env!("CARGO_PKG_VERSION"), cfg.listen);
    let server = tokio::spawn(server::run(listener, state, shutdown.clone()));

    let mut term = signal(SignalKind::terminate())?;
    let mut int = signal(SignalKind::interrupt())?;
    tokio::select! {
        _ = term.recv() => tracing::info!("SIGTERM, stopping"),
        _ = int.recv() => tracing::info!("SIGINT, stopping"),
        () = gpu_lost.cancelled() => {}
    }

    shutdown.cancel();
    stop_children(slot_cache, &children, supervised, server).await;
    Ok(gpu_lost.is_cancelled())
}

/// Stops the engines after the request handlers got the shutdown signal.
async fn stop_children(slot_cache: Option<SlotCache>, children: &CancellationToken, supervised: Vec<JoinHandle<()>>, server: JoinHandle<()>) {
    // Save the prompt cache while llama-server still runs (about 0.3 s).
    if let Some(cache) = slot_cache {
        #[expect(clippy::let_underscore_must_use, reason = "the server stops also when this part takes too long")]
        let _ = tokio::time::timeout(Duration::from_secs(8), cache.save_now()).await;
    }
    children.cancel();
    for task in supervised {
        #[expect(clippy::let_underscore_must_use, reason = "the server stops also when this part takes too long")]
        let _ = tokio::time::timeout(Duration::from_secs(8), task).await;
    }
    #[expect(clippy::let_underscore_must_use, reason = "the server stops also when this part takes too long")]
    let _ = tokio::time::timeout(Duration::from_secs(2), server).await;
}

/// Starts llama-server and its prompt cache, and returns the proxy in front of it.
fn start_llm(llm_cfg: &LlmConfig, children: &CancellationToken, shutdown: &CancellationToken, supervised: &mut Vec<JoinHandle<()>>) -> Result<(LlmProxy, Option<SlotCache>)> {
    let assistant_hub_llm::specs::Setup { specs, slots_usable, active, starts } = assistant_hub_llm::specs::setup(llm_cfg);
    supervised.push(assistant_hub_supervisor::spawn_source(specs, children.clone()));
    let mut slot_cache = None;
    if slots_usable {
        let cache = SlotCache::new(llm_cfg.internal_port, llm_cfg.slot_dir.clone(), llm_cfg.slot_file(), starts, Duration::from_secs(5))?
            .per_engine(active, llm_cfg.slot_file_for(assistant_hub_llm::engine::EngineKind::Ik));
        tokio::spawn(cache.clone().run(shutdown.clone()));
        slot_cache = Some(cache);
    }
    let proxy = LlmProxy::new(llm_cfg.internal_port, llm_cfg.api_key.clone())?
        .with_retry_empty(llm_cfg.reasoning && llm_cfg.retry_empty)
        .with_area_in_user(llm_cfg.area_in_user)
        .with_deferred_tools(llm_cfg.defer_tools.clone());
    Ok((proxy, slot_cache))
}

/// Loads the STT engine into this process. A failure leaves the server without STT.
async fn load_stt(cfg: &SttConfig) -> Result<Option<Arc<dyn assistant_hub_speech::stt::SpeechToText>>> {
    let (lib, model) = (cfg.lib.clone(), cfg.model.clone());
    Ok(match tokio::task::spawn_blocking(move || assistant_hub_speech::stt::Parakeet::load(&lib, &model)).await? {
        Ok(p) => Some(Arc::new(p)),
        Err(err) => {
            tracing::error!("STT is not available: {err:#}");
            None
        }
    })
}

/// The optional cleanup of the STT audio (Hush), in this process on the CPU. A
/// failure leaves STT on the raw audio, it never stops the server.
async fn load_denoise(cfg: &SttConfig) -> Result<Option<Arc<dyn assistant_hub_speech::denoise::Denoise>>> {
    let Some(d) = cfg.denoise.clone() else {
        return Ok(None);
    };
    Ok(match tokio::task::spawn_blocking(move || assistant_hub_speech::denoise::Hush::load(&d.lib, &d.model, d.atten_lim_db)).await? {
        Ok(h) => Some(Arc::new(h)),
        Err(err) => {
            tracing::error!("STT cleanup is not available, STT hears the raw audio: {err:#}");
            None
        }
    })
}

/// Web search, SearXNG in this process.
async fn load_search(cfg: Option<SearchConfig>) -> Result<Option<Arc<dyn SearchBackend>>> {
    let Some(search_cfg) = cfg else {
        return Ok(None);
    };
    Ok(match tokio::task::spawn_blocking(move || assistant_hub_search::search::SearXng::load(&search_cfg)).await? {
        Ok(s) => Some(Arc::new(assistant_hub_search::search::SearXngBackend(Arc::new(s)))),
        Err(err) => {
            tracing::error!("web search is not available: {err:#}");
            None
        }
    })
}

/// The media index loads its model and syncs in the background.
fn start_media(cfg: Option<MediaConfig>, jellyfin: Option<&Arc<Jellyfin>>, shutdown: &CancellationToken) -> Option<Arc<MediaIndex>> {
    let (cfg, jellyfin) = cfg.zip(jellyfin)?;
    let index = MediaIndex::new(cfg, jellyfin.clone());
    jellyfin.attach_media(index.clone());
    tokio::spawn(index.clone().run(shutdown.clone()));
    Some(index)
}

#[cfg(test)]
mod tests {
    #[test]
    fn time_formats() {
        let now = jiff::ZonedDateTime::now();
        let log = now.strftime("%Y-%m-%dT%H:%M:%S%.6f%:z").to_string();
        // 2026-11-22T12:00:00.123456+01:00
        assert_eq!(log.len(), 32, "{log}");
        assert_eq!(log.get(19..20), Some("."), "{log}");
        let stem = now.strftime("%Y%m%d-%H%M%S-%3f").to_string();
        // 20261122-120000-123
        assert_eq!(stem.len(), 19, "{stem}");
        assert_eq!(now.strftime("%Y-%m-%d").to_string().len(), 10);
    }

    /// `TZ=Europe/Berlin` needs the time zone database of the system
    /// (`/usr/share/zoneinfo`, feature `tzdb-zoneinfo`). Without it, jiff
    /// falls back to UTC and the log shows UTC times.
    #[test]
    fn a_named_time_zone_is_found() {
        let berlin = jiff::tz::db().get("Europe/Berlin").expect("Europe/Berlin in the system database");
        let winter = jiff::Timestamp::from_second(1_795_464_000).unwrap(); // 2026-11-23T16:00:00Z
        assert_eq!(berlin.to_offset(winter).seconds(), 3600);
    }
}
