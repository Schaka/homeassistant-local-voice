//! The variables of STT, of its cleanup and of TTS. `docs/configuration.md` lists them.

use std::path::PathBuf;

use anyhow::{Result, bail};
use assistant_hub_base::env::Env;

#[derive(Debug, Clone)]
pub struct SttConfig {
    pub lib: PathBuf,
    pub model: PathBuf,
    pub model_name: String,
    /// `PARAKEET_DEVICE`. None: the first Vulkan GPU, or the CPU without one.
    pub device: Option<String>,
    pub debug_dir: Option<PathBuf>,
    /// `STT_DENOISE=hush`: Hush cleans the audio before STT. None: off.
    pub denoise: Option<DenoiseConfig>,
}

#[derive(Debug, Clone)]
pub struct DenoiseConfig {
    pub lib: PathBuf,
    pub model: PathBuf,
    /// The most that Hush may lower any part of the signal, in dB. 100 is no limit.
    pub atten_lim_db: f32,
}

/// Where TTS runs. `Auto` picks Vulkan when a Vulkan GPU exists, else the CPU.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TtsBackend {
    Auto,
    Vulkan,
    Cpu,
}

impl TtsBackend {
    pub fn parse(value: &str) -> Result<Self> {
        Ok(match value {
            "auto" => Self::Auto,
            "vulkan" => Self::Vulkan,
            "cpu" => Self::Cpu,
            other => bail!("unknown TTS_BACKEND={other} (expected auto, vulkan or cpu)"),
        })
    }

    /// The value for the audiocpp_server configuration. `Auto` must be resolved first.
    pub fn name(self) -> &'static str {
        match self {
            Self::Vulkan | Self::Auto => "vulkan",
            Self::Cpu => "cpu",
        }
    }
}

#[derive(Debug, Clone)]
pub struct TtsConfig {
    pub server_bin: PathBuf,
    pub dir: PathBuf,
    pub model_filename: String,
    pub model_id: String,
    pub language: String,
    pub voice_id: String,
    pub languages_bcp: Vec<String>,
    pub backend: TtsBackend,
    pub vk_device: u32,
    /// `TTS_THREADS`. None: 2 on a GPU, up to 8 on the CPU.
    pub threads: Option<u32>,
    pub internal_port: u16,
}

impl SttConfig {
    /// The variables of STT and of its cleanup.
    pub fn from_env(env: &Env) -> Result<Self> {
        Ok(Self {
            lib: PathBuf::from(env.var_or("STT_LIB", "/usr/lib/libparakeet.so")),
            model: PathBuf::from(env.var_or("STT_DIR", "/models/stt")).join(env.var_or("STT_MODEL_FILENAME", "parakeet-ctc-0.6b-q8_0.gguf")),
            model_name: env.var_or("STT_MODEL_NAME", "parakeet-ctc-0.6b"),
            device: env.var("PARAKEET_DEVICE"),
            debug_dir: env.var("STT_DEBUG_DIR").map(PathBuf::from),
            denoise: DenoiseConfig::from_env(env)?,
        })
    }
}

impl DenoiseConfig {
    /// `STT_DENOISE=hush` turns the cleanup on. None: off.
    pub fn from_env(env: &Env) -> Result<Option<Self>> {
        match env.var_or("STT_DENOISE", "off").as_str() {
            "off" => Ok(None),
            "hush" => {
                let atten_lim_db: f32 = env.parse_num("STT_DENOISE_ATTEN_DB", 30.0)?;
                if !(0.0..=100.0).contains(&atten_lim_db) {
                    bail!("STT_DENOISE_ATTEN_DB={atten_lim_db} is outside 0 to 100");
                }
                Ok(Some(Self {
                    lib: PathBuf::from(env.var_or("STT_DENOISE_LIB", "/usr/lib/libweya_nc.so")),
                    model: PathBuf::from(env.var_or("STT_DENOISE_MODEL", "/opt/hush/hush-dfnet16k-onnx.tar.gz")),
                    atten_lim_db,
                }))
            }
            other => bail!("unknown STT_DENOISE={other} (expected off or hush)"),
        }
    }
}

impl TtsConfig {
    pub fn from_env(env: &Env) -> Result<Self> {
        Ok(Self {
            server_bin: PathBuf::from(env.var_or("AUDIOCPP_SERVER", "/usr/local/bin/audiocpp_server")),
            dir: PathBuf::from(env.var_or("TTS_DIR", "/models/pocket-tts")),
            model_filename: env.var_or("TTS_MODEL_FILENAME", "pocket-tts-english-q8_0.gguf"),
            model_id: env.var_or("TTS_MODEL_ID", "pocket-tts"),
            language: env.var_or("TTS_LANGUAGE", "english"),
            voice_id: env.var_or("TTS_VOICE_ID", "alba"),
            languages_bcp: env.var_or("TTS_LANGUAGES_BCP", "en").split(',').map(|l| l.trim().to_owned()).filter(|l| !l.is_empty()).collect(),
            backend: TtsBackend::parse(&env.var_or("TTS_BACKEND", "auto"))?,
            vk_device: env.parse_num("VK_DEVICE", 0)?,
            threads: env.var("TTS_THREADS").map(|v| v.parse().map_err(|e| anyhow::anyhow!("invalid TTS_THREADS={v}: {e}"))).transpose()?,
            internal_port: 8100,
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    // ---- the STT cleanup ----

    fn denoise(vars: &[(&str, &str)]) -> Result<Option<DenoiseConfig>> {
        DenoiseConfig::from_env(&Env::of(vars))
    }

    #[test]
    fn stt_cleanup_is_off_by_default() {
        assert!(denoise(&[]).unwrap().is_none());
        assert!(denoise(&[("STT_DENOISE", "off")]).unwrap().is_none());
    }

    #[test]
    fn stt_cleanup_with_hush() {
        let d = denoise(&[("STT_DENOISE", "hush")]).unwrap().unwrap();
        assert_eq!(d.lib, PathBuf::from("/usr/lib/libweya_nc.so"));
        assert_eq!(d.model, PathBuf::from("/opt/hush/hush-dfnet16k-onnx.tar.gz"));
        assert_eq!(d.atten_lim_db, 30.0);
        let d = denoise(&[("STT_DENOISE", "hush"), ("STT_DENOISE_ATTEN_DB", "100")]).unwrap().unwrap();
        assert_eq!(d.atten_lim_db, 100.0);
    }

    #[test]
    fn stt_cleanup_rejects_bad_values() {
        assert!(denoise(&[("STT_DENOISE", "rnnoise")]).is_err());
        assert!(denoise(&[("STT_DENOISE", "hush"), ("STT_DENOISE_ATTEN_DB", "-3")]).is_err());
        assert!(denoise(&[("STT_DENOISE", "hush"), ("STT_DENOISE_ATTEN_DB", "loud")]).is_err());
    }
}
