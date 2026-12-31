//! The variables of the optional LLM. `docs/configuration.md` lists them.

use std::path::PathBuf;

use anyhow::{Context, Result, bail};
use assistant_hub_base::env::Env;

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum LlmSource {
    File(PathBuf),
    HfRepo(String),
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Family {
    Ling3,
    Minicpm5,
    Lfm3,
    Qwen35,
    Granite4,
}

impl Family {
    pub fn parse(value: &str) -> Result<Self> {
        Ok(match value {
            "ling3" => Self::Ling3,
            "minicpm5" => Self::Minicpm5,
            "lfm3" => Self::Lfm3,
            "qwen35" => Self::Qwen35,
            "granite4" => Self::Granite4,
            other => bail!("unknown LLM_FAMILY={other} (expected ling3, minicpm5, lfm3, qwen35 or granite4)"),
        })
    }

    /// Thinking tokens per reply when `LLM_REASONING_BUDGET` is not set.
    /// Ling, MiniCPM5 and LFM3 answer as well with 128 as with 256 or more
    /// (docs/llm.md), and a larger budget only adds time.
    pub fn default_reasoning_budget(self) -> i32 {
        match self {
            Self::Ling3 | Self::Minicpm5 => 128,
            // Measured on 2026-11-24: as many right answers as 128, a third less time (docs/llm.md).
            Self::Lfm3 => 64,
            Self::Qwen35 | Self::Granite4 => 512,
        }
    }

    /// The family from a model file or repository name.
    pub fn detect(name: &str) -> Option<Self> {
        let name = name.to_lowercase();
        if name.contains("ling-3") {
            Some(Self::Ling3)
        } else if name.contains("minicpm5") {
            Some(Self::Minicpm5)
        } else if name.contains("lfm3-") {
            Some(Self::Lfm3)
        } else if name.contains("qwen3.5") || name.contains("qwen3_5") {
            Some(Self::Qwen35)
        } else if name.contains("granite-4") {
            Some(Self::Granite4)
        } else {
            None
        }
    }
}

/// `LLM_ENGINE`: which program runs the model.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum EngineChoice {
    /// The server picks the faster engine for the model and the device.
    Auto,
    /// Always llama.cpp.
    LlamaCpp,
    /// ik_llama.cpp, whenever the device is the CPU.
    Ik,
}

impl EngineChoice {
    pub fn parse(value: &str) -> Result<Self> {
        Ok(match value {
            "auto" => Self::Auto,
            "llamacpp" => Self::LlamaCpp,
            "ik" => Self::Ik,
            other => bail!("unknown LLM_ENGINE={other} (expected auto, llamacpp or ik)"),
        })
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Ctx {
    K16,
    K32,
    K64,
    K128,
    K256,
}

impl Ctx {
    pub fn parse(value: &str) -> Result<Self> {
        Ok(match value {
            "16k" => Self::K16,
            "32k" => Self::K32,
            "64k" => Self::K64,
            "128k" => Self::K128,
            "256k" => Self::K256,
            other => bail!("unknown LLM_CTX={other} (expected 16k, 32k, 64k, 128k or 256k)"),
        })
    }

    pub fn label(self) -> &'static str {
        match self {
            Self::K16 => "16k",
            Self::K32 => "32k",
            Self::K64 => "64k",
            Self::K128 => "128k",
            Self::K256 => "256k",
        }
    }
}

#[derive(Debug, Clone)]
pub struct LlmConfig {
    /// llama-server of llama.cpp.
    pub server_bin: PathBuf,
    /// llama-server of ik_llama.cpp.
    pub ik_bin: PathBuf,
    pub engine: EngineChoice,
    pub source: LlmSource,
    pub model_name: String,
    pub family: Family,
    pub device: String,
    pub gpu_layers: String,
    pub ctx: Ctx,
    pub reasoning: bool,
    pub reasoning_budget: i32,
    /// Limit for the tokens of one reply (`--n-predict`). A value of 0
    /// removes the limit. A bad generation can then fill the whole context.
    pub max_tokens: u32,
    pub api_key: Option<String>,
    pub extra_args: Vec<String>,
    pub slot_cache: bool,
    pub template_fix: bool,
    /// Repeat a reply that has no text and no tool call once, with thinking off.
    pub retry_empty: bool,
    /// Move the "You are in area ..." line of Home Assistant from the system
    /// message to the last user message, so that all satellites share one
    /// prompt cache.
    pub area_in_user: bool,
    /// Name patterns of the Home Assistant tools that the proxy leaves out of
    /// the prompt until the model asks for them with `search_tools`. Empty:
    /// every tool stays in the prompt. Only for LFM3 (`crates/llm/src/defer.rs`).
    pub defer_tools: Vec<String>,
    pub internal_port: u16,
    pub hf_cache_dir: PathBuf,
    pub slot_dir: PathBuf,
}

impl LlmConfig {
    /// A complete configuration for tests: Ling-3.0-tiny from a file, CPU only.
    #[cfg(test)]
    pub(crate) fn for_test() -> Self {
        Self {
            server_bin: PathBuf::from("/opt/llama.cpp/llama-server"),
            ik_bin: PathBuf::from("/opt/ik_llama.cpp/llama-server"),
            engine: EngineChoice::Auto,
            source: LlmSource::File(PathBuf::from("/models/llm/Ling-3.0-tiny-Q4_K_M.gguf")),
            model_name: "Ling-3.0-tiny-Q4_K_M".into(),
            family: Family::Ling3,
            device: "none".into(),
            gpu_layers: "auto".into(),
            ctx: Ctx::K64,
            reasoning: true,
            reasoning_budget: 512,
            max_tokens: 1024,
            api_key: None,
            extra_args: vec![],
            slot_cache: true,
            template_fix: true,
            retry_empty: true,
            area_in_user: true,
            defer_tools: vec![],
            internal_port: 8081,
            hf_cache_dir: PathBuf::from("/models/llm/hf"),
            slot_dir: PathBuf::from("/models/llm/slots"),
        }
    }

    /// File name of the saved prompt cache. It holds the model and the context
    /// size, because a cache of another model or size cannot be restored.
    pub fn slot_file(&self) -> String {
        self.slot_file_for(crate::engine::EngineKind::LlamaCpp)
    }

    /// The file of one engine: the formats of the engines differ, so each
    /// engine reads only its own file.
    pub fn slot_file_for(&self, engine: crate::engine::EngineKind) -> String {
        let tag = match engine {
            crate::engine::EngineKind::LlamaCpp => String::new(),
            crate::engine::EngineKind::Ik => "-ik".to_owned(),
        };
        format!("{}-{}{tag}.slot", self.model_name, self.ctx.label()).chars().map(|c| if c.is_ascii_alphanumeric() || matches!(c, '.' | '_' | '-') { c } else { '_' }).collect()
    }
}

impl LlmConfig {
    /// None without `LLM_MODEL_FILENAME` and `LLM_HF_REPO`.
    pub fn from_env(env: &Env) -> Result<Option<Self>> {
        let file = env.var("LLM_MODEL_FILENAME");
        let repo = env.var("LLM_HF_REPO");
        let llm_dir = PathBuf::from(env.var_or("LLM_DIR", "/models/llm"));
        let (source, default_name, detect_from) = match (file, repo) {
            (Some(_), Some(_)) => bail!("set LLM_MODEL_FILENAME or LLM_HF_REPO, not both"),
            (None, None) => return Ok(None),
            (Some(file), None) => {
                let name = file.strip_suffix(".gguf").unwrap_or(&file).to_owned();
                (LlmSource::File(llm_dir.join(&file)), name, file)
            }
            (None, Some(repo)) => {
                let name = model_name_from_repo(&repo);
                (LlmSource::HfRepo(repo.clone()), name, repo)
            }
        };
        let family = match env.var("LLM_FAMILY") {
            Some(f) => Family::parse(&f)?,
            None => Family::detect(&detect_from).with_context(|| format!("set LLM_FAMILY (ling3, minicpm5, lfm3, qwen35 or granite4) for {detect_from}"))?,
        };
        // a Home Assistant prompt with all tools has 4,500 to 8,000 tokens, so 16k leaves room for a conversation
        let ctx = Ctx::parse(&env.var_or("LLM_CTX", "16k"))?;
        if ctx == Ctx::K256 && !matches!(family, Family::Ling3 | Family::Lfm3) {
            bail!("LLM_CTX=256k is only supported for LLM_FAMILY=ling3 or lfm3 (others: max 128k)");
        }
        let reasoning = match env.var_or("LLM_REASONING", "on").as_str() {
            "on" => family != Family::Granite4,
            "off" => false,
            other => bail!("unknown LLM_REASONING={other} (expected on or off)"),
        };
        Ok(Some(Self {
            server_bin: PathBuf::from(env.var_or("LLAMA_SERVER", "/opt/llama.cpp/llama-server")),
            ik_bin: PathBuf::from(env.var_or("IK_LLAMA_SERVER", "/opt/ik_llama.cpp/llama-server")),
            engine: EngineChoice::parse(&env.var_or("LLM_ENGINE", "auto"))?,
            source,
            model_name: env.var("LLM_MODEL_NAME").unwrap_or(default_name),
            family,
            device: env.var_or("LLM_DEVICE", "none"),
            gpu_layers: env.var_or("LLM_GPU_LAYERS", "auto"),
            ctx,
            reasoning,
            reasoning_budget: reasoning_budget(env, family)?,
            max_tokens: env.parse_num("LLM_MAX_TOKENS", 1024u32)?,
            api_key: env.var("LLM_API_KEY"),
            extra_args: env.var("LLM_EXTRA_ARGS").map(|a| a.split_whitespace().map(str::to_owned).collect()).unwrap_or_default(),
            slot_cache: env.on_off("LLM_SLOT_CACHE", true)?,
            template_fix: env.on_off("LLM_TEMPLATE_FIX", true)?,
            retry_empty: env.on_off("LLM_RETRY_EMPTY", true)?,
            area_in_user: env.on_off("LLM_AREA_IN_USER", true)?,
            defer_tools: defer_tools_from_env(env, family)?,
            internal_port: 8081,
            hf_cache_dir: llm_dir.join("hf"),
            slot_dir: llm_dir.join("slots"),
        }))
    }
}

/// `LLM_DEFER_TOOLS`: `off`, `on` (the default patterns) or a comma list of
/// tool name patterns with `*`. Other families than LFM3 get an empty list,
/// because only the LFM3 chat template can hide tools.
fn defer_tools_from_env(env: &Env, family: Family) -> Result<Vec<String>> {
    let patterns: Vec<String> = match env.var("LLM_DEFER_TOOLS").as_deref() {
        None | Some("off") => return Ok(vec![]),
        Some("on") => crate::defer::DEFAULT_PATTERNS.iter().map(|p| (*p).to_owned()).collect(),
        Some(list) => list.split(',').map(str::trim).filter(|p| !p.is_empty()).map(str::to_owned).collect(),
    };
    if patterns.iter().any(|p| p.contains(char::is_whitespace)) {
        bail!("LLM_DEFER_TOOLS has a pattern with a space (expected off, on or tool name patterns separated by commas)");
    }
    if family != Family::Lfm3 {
        tracing::warn!("LLM_DEFER_TOOLS works only with LLM_FAMILY=lfm3, every tool stays in the prompt");
        return Ok(vec![]);
    }
    Ok(patterns)
}

/// `inclusionAI/Ling-3.0-tiny-GGUF:Q4_K_M` becomes `Ling-3.0-tiny-Q4_K_M`.
pub fn model_name_from_repo(repo: &str) -> String {
    let repo = repo.rsplit('/').next().unwrap_or(repo);
    let (name, tag) = match repo.split_once(':') {
        Some((name, tag)) => (name, Some(tag)),
        None => (repo, None),
    };
    let name = name.strip_suffix("-GGUF").unwrap_or(name);
    match tag {
        Some(tag) => format!("{name}-{tag}"),
        None => name.to_owned(),
    }
}

/// llama-server takes -1 (no limit), 0 and positive numbers. It refuses a lower
/// one at each start, so the server refuses it here.
fn reasoning_budget(env: &Env, family: Family) -> Result<i32> {
    let budget = env.parse_num("LLM_REASONING_BUDGET", family.default_reasoning_budget())?;
    anyhow::ensure!(budget >= -1, "invalid LLM_REASONING_BUDGET={budget}: use -1 (no limit), 0 or a positive number");
    Ok(budget)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn repo_names() {
        assert_eq!(model_name_from_repo("inclusionAI/Ling-3.0-tiny-GGUF:Q4_K_M"), "Ling-3.0-tiny-Q4_K_M");
        assert_eq!(model_name_from_repo("org/Model-GGUF"), "Model");
        assert_eq!(model_name_from_repo("Model"), "Model");
    }

    #[test]
    fn family_detection() {
        assert_eq!(Family::detect("inclusionAI/Ling-3.0-tiny-GGUF:Q4_K_M"), Some(Family::Ling3));
        assert_eq!(Family::detect("MiniCPM5-2B-Q4_K_M.gguf"), Some(Family::Minicpm5));
        assert_eq!(Family::detect("openbmb/MiniCPM5-15B-A2.5B-GGUF:Q4_K_M"), Some(Family::Minicpm5));
        assert_eq!(Family::detect("LiquidAI/LFM3-1.7B-GGUF"), Some(Family::Lfm3));
        assert_eq!(Family::detect("Qwen3.5-4B.gguf"), Some(Family::Qwen35));
        assert_eq!(Family::detect("granite-4.0-h-tiny.gguf"), Some(Family::Granite4));
        assert_eq!(Family::detect("llama-3.gguf"), None);
    }

    #[test]
    fn budgets_per_family() {
        assert_eq!(Family::Lfm3.default_reasoning_budget(), 64);
        assert_eq!(Family::Minicpm5.default_reasoning_budget(), 128);
        assert_eq!(Family::Ling3.default_reasoning_budget(), 128);
        assert_eq!(Family::Qwen35.default_reasoning_budget(), 512);
        assert_eq!(Family::Granite4.default_reasoning_budget(), 512);
    }

    #[test]
    fn slot_file_is_sanitized() {
        let cfg = LlmConfig { model_name: "Ling 3/tiny:Q4".into(), ..LlmConfig::for_test() };
        assert_eq!(cfg.slot_file(), "Ling_3_tiny_Q4-64k.slot");
    }

    // ---- the LLM variables ----

    fn llm(vars: &[(&str, &str)]) -> Result<Option<LlmConfig>> {
        LlmConfig::from_env(&Env::of(vars))
    }

    fn err(vars: &[(&str, &str)]) -> String {
        format!("{:#}", llm(vars).unwrap_err())
    }

    #[test]
    fn no_model_means_no_llm() {
        assert!(llm(&[]).unwrap().is_none());
        assert!(llm(&[("LLM_FAMILY", "ling3"), ("LLM_CTX", "32k")]).unwrap().is_none());
        assert!(llm(&[("LLM_HF_REPO", "   ")]).unwrap().is_none(), "blank is unset");
    }

    #[test]
    fn defaults_for_a_hugging_face_model() {
        let c = llm(&[("LLM_HF_REPO", "inclusionAI/Ling-3.0-tiny-GGUF:Q4_K_M")]).unwrap().unwrap();
        assert_eq!(c.source, LlmSource::HfRepo("inclusionAI/Ling-3.0-tiny-GGUF:Q4_K_M".into()));
        assert_eq!(c.model_name, "Ling-3.0-tiny-Q4_K_M");
        assert_eq!(c.family, Family::Ling3);
        assert_eq!(c.server_bin, PathBuf::from("/opt/llama.cpp/llama-server"));
        assert_eq!(c.device, "none");
        assert_eq!(c.gpu_layers, "auto");
        assert_eq!(c.ctx, Ctx::K16);
        assert!(c.reasoning);
        assert_eq!(c.reasoning_budget, 128);
        assert_eq!(c.max_tokens, 1024);
        assert_eq!(c.api_key, None);
        assert!(c.extra_args.is_empty());
        assert!(c.slot_cache && c.template_fix && c.retry_empty && c.area_in_user);
        assert_eq!(c.internal_port, 8081);
        assert_eq!(c.hf_cache_dir, PathBuf::from("/models/llm/hf"));
        assert_eq!(c.slot_dir, PathBuf::from("/models/llm/slots"));
    }

    #[test]
    fn a_model_file_lives_in_the_llm_folder() {
        let c = llm(&[("LLM_MODEL_FILENAME", "MiniCPM5-2B-Q4_K_M.gguf"), ("LLM_DIR", "/data/llm")]).unwrap().unwrap();
        assert_eq!(c.source, LlmSource::File("/data/llm/MiniCPM5-2B-Q4_K_M.gguf".into()));
        assert_eq!(c.model_name, "MiniCPM5-2B-Q4_K_M");
        assert_eq!(c.family, Family::Minicpm5);
        assert_eq!(c.reasoning_budget, 128);
        assert_eq!(c.hf_cache_dir, PathBuf::from("/data/llm/hf"));
        assert_eq!(c.slot_dir, PathBuf::from("/data/llm/slots"));
    }

    #[test]
    fn one_source_only() {
        let e = err(&[("LLM_HF_REPO", "a/Ling-3.0-tiny-GGUF"), ("LLM_MODEL_FILENAME", "x.gguf")]);
        assert!(e.contains("not both"), "{e}");
    }

    #[test]
    fn the_family_is_detected_or_must_be_set() {
        let e = err(&[("LLM_MODEL_FILENAME", "mystery-7b.gguf")]);
        assert!(e.contains("set LLM_FAMILY") && e.contains("mystery-7b.gguf"), "{e}");
        let c = llm(&[("LLM_MODEL_FILENAME", "mystery-7b.gguf"), ("LLM_FAMILY", "lfm3")]).unwrap().unwrap();
        assert_eq!(c.family, Family::Lfm3);
        assert_eq!(c.reasoning_budget, 64);
        let e = err(&[("LLM_MODEL_FILENAME", "x.gguf"), ("LLM_FAMILY", "llama")]);
        assert!(e.contains("unknown LLM_FAMILY=llama"), "{e}");
    }

    #[test]
    fn context_sizes_and_the_256k_limit() {
        let ctx = |family: &str, ctx: &str| llm(&[("LLM_MODEL_FILENAME", "x.gguf"), ("LLM_FAMILY", family), ("LLM_CTX", ctx)]);
        assert_eq!(ctx("ling3", "256k").unwrap().unwrap().ctx, Ctx::K256);
        assert_eq!(ctx("lfm3", "256k").unwrap().unwrap().ctx, Ctx::K256);
        assert_eq!(ctx("minicpm5", "128k").unwrap().unwrap().ctx, Ctx::K128);
        assert_eq!(ctx("minicpm5", "32k").unwrap().unwrap().ctx, Ctx::K32);
        assert!(format!("{:#}", ctx("minicpm5", "256k").unwrap_err()).contains("only supported"));
        assert_eq!(ctx("ling3", "16k").unwrap().unwrap().ctx, Ctx::K16);
        assert!(format!("{:#}", ctx("ling3", "8k").unwrap_err()).contains("unknown LLM_CTX=8k"));
    }

    #[test]
    fn reasoning_and_its_budget() {
        let base = [("LLM_MODEL_FILENAME", "Ling-3.0-tiny.gguf")];
        let with = |extra: &[(&str, &str)]| {
            let mut v = base.to_vec();
            v.extend_from_slice(extra);
            llm(&v)
        };
        assert!(!with(&[("LLM_REASONING", "off")]).unwrap().unwrap().reasoning);
        assert!(with(&[("LLM_REASONING", "on")]).unwrap().unwrap().reasoning);
        assert!(format!("{:#}", with(&[("LLM_REASONING", "maybe")]).unwrap_err()).contains("expected on or off"));
        assert_eq!(with(&[("LLM_REASONING_BUDGET", "64")]).unwrap().unwrap().reasoning_budget, 64);
        // Granite has no thinking mode, whatever the setting says.
        let g = llm(&[("LLM_MODEL_FILENAME", "granite-4.0-h-tiny.gguf"), ("LLM_REASONING", "on")]).unwrap().unwrap();
        assert!(!g.reasoning);
    }

    #[test]
    fn the_engine_choice() {
        let engine = |v: &[(&str, &str)]| {
            let mut vars = vec![("LLM_MODEL_FILENAME", "Ling-3.0-tiny.gguf")];
            vars.extend_from_slice(v);
            llm(&vars)
        };
        let c = engine(&[]).unwrap().unwrap();
        assert_eq!(c.engine, EngineChoice::Auto);
        assert_eq!(c.ik_bin, PathBuf::from("/opt/ik_llama.cpp/llama-server"));
        assert_eq!(engine(&[("LLM_ENGINE", "ik")]).unwrap().unwrap().engine, EngineChoice::Ik);
        assert_eq!(engine(&[("LLM_ENGINE", "llamacpp"), ("IK_LLAMA_SERVER", "/x/ik")]).unwrap().unwrap().engine, EngineChoice::LlamaCpp);
        let c = engine(&[("IK_LLAMA_SERVER", "/x/ik")]).unwrap().unwrap();
        assert_eq!(c.ik_bin, PathBuf::from("/x/ik"));
        let e = format!("{:#}", engine(&[("LLM_ENGINE", "vllm")]).unwrap_err());
        assert!(e.contains("unknown LLM_ENGINE=vllm"), "{e}");
    }

    #[test]
    fn deferred_tools_are_off_by_default_and_only_for_lfm3() {
        let lfm = |v: &[(&str, &str)]| {
            let mut vars = vec![("LLM_MODEL_FILENAME", "LFM3-1.7B-Q8_0.gguf")];
            vars.extend_from_slice(v);
            llm(&vars)
        };
        assert!(lfm(&[]).unwrap().unwrap().defer_tools.is_empty());
        assert!(lfm(&[("LLM_DEFER_TOOLS", "off")]).unwrap().unwrap().defer_tools.is_empty());
        let on = lfm(&[("LLM_DEFER_TOOLS", "on")]).unwrap().unwrap();
        assert_eq!(on.family, Family::Lfm3);
        assert_eq!(on.defer_tools, crate::defer::DEFAULT_PATTERNS);
        let list = lfm(&[("LLM_DEFER_TOOLS", " intent__*Timer* ,media_player__HassMediaPause,")]).unwrap().unwrap();
        assert_eq!(list.defer_tools, ["intent__*Timer*", "media_player__HassMediaPause"]);
        let e = format!("{:#}", lfm(&[("LLM_DEFER_TOOLS", "intent__ Timer")]).unwrap_err());
        assert!(e.contains("LLM_DEFER_TOOLS"), "{e}");
        let ling = llm(&[("LLM_MODEL_FILENAME", "Ling-3.0-tiny.gguf"), ("LLM_DEFER_TOOLS", "on")]).unwrap().unwrap();
        assert!(ling.defer_tools.is_empty(), "only the LFM3 template can hide tools");
    }

    #[test]
    fn each_engine_has_its_own_slot_file() {
        use crate::engine::EngineKind;
        let cfg = LlmConfig::for_test();
        assert_eq!(cfg.slot_file(), "Ling-3.0-tiny-Q4_K_M-64k.slot");
        assert_eq!(cfg.slot_file_for(EngineKind::LlamaCpp), cfg.slot_file());
        assert_eq!(cfg.slot_file_for(EngineKind::Ik), "Ling-3.0-tiny-Q4_K_M-64k-ik.slot");
    }

    #[test]
    fn the_remaining_llm_variables() {
        let c = llm(&[
            ("LLM_MODEL_FILENAME", "Ling-3.0-tiny.gguf"),
            ("LLAMA_SERVER", "/usr/bin/llama-server"),
            ("LLM_DEVICE", "Vulkan0"),
            ("LLM_GPU_LAYERS", "99"),
            ("LLM_MAX_TOKENS", "0"),
            ("LLM_API_KEY", " secret "),
            ("LLM_EXTRA_ARGS", "-fa  off\t--n-cpu-moe 8"),
            ("LLM_SLOT_CACHE", "off"),
            ("LLM_TEMPLATE_FIX", "off"),
            ("LLM_RETRY_EMPTY", "off"),
            ("LLM_AREA_IN_USER", "off"),
            ("LLM_MODEL_NAME", "my-model"),
        ])
        .unwrap()
        .unwrap();
        assert_eq!(c.server_bin, PathBuf::from("/usr/bin/llama-server"));
        assert_eq!((c.device.as_str(), c.gpu_layers.as_str()), ("Vulkan0", "99"));
        assert_eq!(c.max_tokens, 0);
        assert_eq!(c.api_key.as_deref(), Some("secret"));
        assert_eq!(c.extra_args, ["-fa", "off", "--n-cpu-moe", "8"]);
        assert!(!c.slot_cache && !c.template_fix && !c.retry_empty && !c.area_in_user);
        assert_eq!(c.model_name, "my-model");
    }

    #[test]
    fn bad_values_are_errors_that_name_the_variable() {
        let base = [("LLM_MODEL_FILENAME", "Ling-3.0-tiny.gguf")];
        for (name, value) in [
            ("LLM_MAX_TOKENS", "many"),
            ("LLM_SLOT_CACHE", "yes"),
            ("LLM_TEMPLATE_FIX", "1"),
            ("LLM_RETRY_EMPTY", "1"),
            ("LLM_REASONING_BUDGET", "a few"),
            ("LLM_REASONING_BUDGET", "-2"),
            ("LLM_AREA_IN_USER", "1"),
        ] {
            let mut v = base.to_vec();
            v.push((name, value));
            let e = format!("{:#}", llm(&v).unwrap_err());
            assert!(e.contains(name), "{e}");
        }
    }
}
