//! One GPU job at a time, and a restart when the GPU is lost.
//!
//! STT (parakeet.cpp in this process) and TTS (audiocpp_server) have their own
//! Vulkan contexts. On small GPUs concurrent kernels from both can trip a GPU
//! reset, so every STT and TTS call holds this lock. All GPU work starts in
//! this process, so an in-process lock is enough.

use std::io::Read;
use std::process::Stdio;
use std::sync::Arc;
use std::sync::atomic::{AtomicU32, Ordering};
use std::time::{Duration, Instant};

use anyhow::Context;
use tokio::sync::{Mutex, OwnedMutexGuard};
use tokio_util::sync::CancellationToken;

/// Signs of a dead GPU (amdgpu reset, VK_ERROR_DEVICE_LOST). A timeout of the
/// TTS engine is also a sign: a GPU that stops running kernels leaves
/// audiocpp_server waiting forever. After three of these signs, neither engine
/// recovers on its own. They count only for an engine that runs on the GPU.
/// On the CPU, a timeout means a long text on a slow CPU, and a restart of the
/// container does not make the CPU faster.
const FAULT_SIGNS: &[&str] = &["device lost", "devicelost", "context is lost", "http error 500", "timed out", "timeout"];
const FAULT_THRESHOLD: u32 = 3;
const LOCK_TIMEOUT: Duration = Duration::from_secs(20);

/// The speech engine that reports a result.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Speech {
    Stt,
    Tts,
}

#[derive(Clone)]
pub struct Gpu {
    lock: Arc<Mutex<()>>,
    faults: Arc<AtomicU32>,
    lost: CancellationToken,
    stt_on_gpu: bool,
    tts_on_gpu: bool,
}

impl Gpu {
    /// `lost` fires after 3 GPU faults in a row. The server then exits with an
    /// error, and the restart policy of the container starts it fresh.
    pub fn new(lost: CancellationToken, stt_on_gpu: bool, tts_on_gpu: bool) -> Self {
        Self { lock: Arc::new(Mutex::new(())), faults: Arc::new(AtomicU32::new(0)), lost, stt_on_gpu, tts_on_gpu }
    }

    fn on_gpu(&self, engine: Speech) -> bool {
        match engine {
            Speech::Stt => self.stt_on_gpu,
            Speech::Tts => self.tts_on_gpu,
        }
    }

    pub async fn acquire(&self) -> anyhow::Result<OwnedMutexGuard<()>> {
        tokio::time::timeout(LOCK_TIMEOUT, self.lock.clone().lock_owned()).await.context("GPU busy (previous STT/TTS request still running)")
    }

    pub fn success(&self, engine: Speech) {
        if !self.on_gpu(engine) {
            return;
        }
        let old = self.faults.swap(0, Ordering::Relaxed);
        if old > 0 {
            tracing::info!("GPU recovered (cleared {old} faults)");
        }
    }

    pub fn failure(&self, engine: Speech, err: &anyhow::Error) {
        let text = format!("{err:#}").to_lowercase();
        if !self.on_gpu(engine) || !FAULT_SIGNS.iter().any(|s| text.contains(s)) {
            tracing::warn!("non-GPU failure (not counted): {err:#}");
            return;
        }
        let count = self.faults.fetch_add(1, Ordering::Relaxed) + 1;
        tracing::warn!("GPU fault {count}/{FAULT_THRESHOLD}: {err:#}");
        if count >= FAULT_THRESHOLD {
            tracing::error!("GPU appears lost after {count} faults, restarting");
            self.lost.cancel();
        }
    }
}

/// Names of the Vulkan GPUs (`Vulkan0`, ...) that ggml finds. Blocking.
///
/// It asks `llama-server --list-devices`, which uses the same ggml Vulkan
/// backend as parakeet.cpp and audio.cpp. Mesa's CPU driver (llvmpipe) is not
/// in the list, because ggml skips CPU devices. An empty list means: run STT
/// and TTS on the CPU.
pub fn vulkan_devices(llama_server: &std::path::Path) -> Vec<String> {
    match list_devices(llama_server) {
        Ok(output) => parse_device_list(&output),
        Err(err) => {
            tracing::warn!("cannot list GPUs with {}: {err:#}", llama_server.display());
            Vec::new()
        }
    }
}

/// A driver that hangs must not hang the start of the server.
const LIST_DEVICES_LIMIT: Duration = Duration::from_secs(60);

/// A process that hangs in the GPU driver can ignore the kill, so this waits a
/// few seconds only and then leaves it behind.
fn reap(child: &mut std::process::Child) -> std::io::Result<()> {
    let deadline = Instant::now() + Duration::from_secs(5);
    while child.try_wait()?.is_none() && Instant::now() < deadline {
        std::thread::sleep(Duration::from_millis(50));
    }
    Ok(())
}

/// The standard output of `llama-server --list-devices`. The list is a few
/// lines, so the pipe cannot fill up before the program ends.
fn list_devices(llama_server: &std::path::Path) -> anyhow::Result<String> {
    let mut child = std::process::Command::new(llama_server).arg("--list-devices").stdin(Stdio::null()).stdout(Stdio::piped()).stderr(Stdio::null()).spawn()?;
    let deadline = Instant::now() + LIST_DEVICES_LIMIT;
    while child.try_wait()?.is_none() {
        if Instant::now() >= deadline {
            child.kill().context("cannot stop it")?;
            reap(&mut child)?;
            anyhow::bail!("it did not end within {LIST_DEVICES_LIMIT:?}");
        }
        std::thread::sleep(Duration::from_millis(50));
    }
    let mut output = String::new();
    child.stdout.take().context("it has no output pipe")?.read_to_string(&mut output)?;
    Ok(output)
}

/// Parses lines like `  Vulkan0: Intel(R) UHD Graphics 730 (15955 MiB, 11874 MiB free)`.
pub fn parse_device_list(output: &str) -> Vec<String> {
    output
        .lines()
        .filter_map(|line| line.trim().split_once(':'))
        .map(|(name, _)| name.trim())
        .filter(|name| name.strip_prefix("Vulkan").is_some_and(|number| number.chars().all(|c| c.is_ascii_digit())))
        .map(str::to_owned)
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn device_list() {
        let gpu = "Available devices:\n  Vulkan0: Intel(R) UHD Graphics 730 (ADL-S GT1) (15955 MiB, 11874 MiB free)\n";
        assert_eq!(parse_device_list(gpu), ["Vulkan0"]);
        assert!(parse_device_list("Available devices:\n  (none)\n").is_empty());
    }

    #[test]
    fn three_gpu_faults_trigger_a_restart() {
        let lost = CancellationToken::new();
        let gpu = Gpu::new(lost.clone(), true, true);
        gpu.failure(Speech::Tts, &anyhow::anyhow!("error sending request for url (http://127.0.0.1:8100/v1/audio/speech): operation timed out"));
        gpu.failure(Speech::Tts, &anyhow::anyhow!("vk: Device Lost"));
        assert!(!lost.is_cancelled());
        gpu.failure(Speech::Tts, &anyhow::anyhow!("HTTP error 500: boom"));
        assert!(lost.is_cancelled());
    }

    #[test]
    fn success_clears_the_fault_count() {
        let lost = CancellationToken::new();
        let gpu = Gpu::new(lost.clone(), true, true);
        gpu.failure(Speech::Tts, &anyhow::anyhow!("vk: Device Lost"));
        gpu.failure(Speech::Tts, &anyhow::anyhow!("vk: Device Lost"));
        gpu.success(Speech::Tts);
        gpu.failure(Speech::Tts, &anyhow::anyhow!("vk: Device Lost"));
        gpu.failure(Speech::Tts, &anyhow::anyhow!("vk: Device Lost"));
        assert!(!lost.is_cancelled());
    }

    #[test]
    fn faults_of_an_engine_on_the_cpu_do_not_count() {
        let lost = CancellationToken::new();
        let gpu = Gpu::new(lost.clone(), true, false);
        for _ in 0..10 {
            gpu.failure(Speech::Tts, &anyhow::anyhow!("operation timed out"));
        }
        assert!(!lost.is_cancelled());
        for _ in 0..3 {
            gpu.failure(Speech::Stt, &anyhow::anyhow!("vk: Device Lost"));
        }
        assert!(lost.is_cancelled());
    }

    #[test]
    fn other_errors_do_not_count() {
        let lost = CancellationToken::new();
        let gpu = Gpu::new(lost.clone(), true, true);
        for _ in 0..10 {
            gpu.failure(Speech::Tts, &anyhow::anyhow!("no such file or directory"));
        }
        assert!(!lost.is_cancelled());
    }
}
