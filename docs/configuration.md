# Configuration reference

You configure the container with environment variables. Each variable has a default, so the container starts without any of them. `assistant-hub` reads them at each start (`src/config.rs` and the `config.rs` of each crate).

## Ports

The server has one port for everything. [architecture.md](architecture.md) lists the routes.

| Variable | Default | Purpose |
|---|---|---|
| `PORT` | `10300` | The only port: Wyoming (STT, TTS) and HTTP (`/llm/v1`, `/mcp`, `/web/search`, `/youtube/search`, `/health`) |
| `BIND_ADDRESS` | `0.0.0.0` | Address to listen on |
| `RUST_LOG` | `info` | Log level, for example `debug` or `info,assistant_hub=debug`. One crate alone has its own name, for example `info,assistant_hub_llm=debug`. `info,engine=debug` shows the full output of llama-server and audiocpp_server. |

Home Assistant connects to `http://<host>:10300/llm/v1` and `http://<host>:10300/mcp`.

Log lines of `assistant-hub` carry the local time with its UTC offset. The time zone comes from the variable `TZ` (for example `Europe/Berlin`). Unraid sets `TZ` for every container.

The hub reads the output of llama-server and audiocpp_server and logs each line with its own time and a level. A line that names a problem (an error, a failure, an abort or a warning) is a warning. The timings of an LLM request are info. All other lines are debug: the model data at each start, the lines of each request and the health probes. When an engine exits by itself or stops answering, the hub logs its last 30 debug lines as warnings.

## Volumes

| Container path | Content |
|---|---|
| `/models/stt` | STT model files |
| `/models/pocket-tts` | TTS model and voice embeddings (`TTS_DIR`) |
| `/models/llm` | LLM files, the Hugging Face cache (`hf/`) and the saved prompt cache (`slots/`). Mount it writable. |

The image contains the default STT and TTS models. Mount a folder only to use other models or to keep LLM downloads.

## Speech to text (STT)

| Variable | Default | Purpose |
|---|---|---|
| `STT_MODEL_FILENAME` | `parakeet-ctc-0.6b-q8_0.gguf` | Model file in `/models/stt` |
| `STT_MODEL_NAME` | `parakeet-ctc-0.6b` | Model name that Home Assistant shows |
| `PARAKEET_DEVICE` | empty | Device for STT: `Vulkan0`, `Vulkan1` or `cpu`. Empty selects the first Vulkan GPU, or the CPU if there is none. |
| `STT_DEBUG_DIR` | empty | Folder for recordings of every STT request (WAV and transcript, newest 200). Use it to compare models on real requests, then turn it off. With `STT_DENOISE`, the audio that STT heard is next to each recording as `*-clean.wav`. |
| `STT_DENOISE` | `off` | `hush` cleans the audio of each request with Hush before STT: noise and a competing speaker, such as a TV ([denoise.md](denoise.md)). |
| `STT_DENOISE_ATTEN_DB` | `30` | The most that Hush may lower any part of the audio, in dB, from 0 to 100. 100 is no limit. 30 kept the first word of a command more often than 100 ([denoise.md](denoise.md#measured)). |
| `STT_DENOISE_MODEL` | `/opt/hush/hush-dfnet16k-onnx.tar.gz` | Hush model bundle. The image contains it outside `/models`, so a mounted model folder does not hide it. |
| `STT_DENOISE_LIB` | `/usr/lib/libweya_nc.so` | Hush library |

## Text to speech (TTS)

| Variable | Default | Purpose |
|---|---|---|
| `TTS_DIR` | `/models/pocket-tts` | Folder with the TTS model and `embeddings/` |
| `TTS_MODEL_FILENAME` | `pocket-tts-english-q8_0.gguf` | Model file in `TTS_DIR` |
| `TTS_MODEL_ID` | `pocket-tts` | Model ID inside audio.cpp |
| `TTS_LANGUAGE` | `english` | PocketTTS language: `english`, `french`, `german`, `italian`, `portuguese` or `spanish` |
| `TTS_LANGUAGES_BCP` | `en` | Language code that Home Assistant shows, for example `de` |
| `TTS_VOICE_ID` | `alba` | Voice embedding in `TTS_DIR/embeddings/` |
| `TTS_BACKEND` | `auto` | `vulkan`, `cpu` or `auto`. `auto` uses Vulkan if the server finds a Vulkan GPU at start, else the CPU. |
| `TTS_THREADS` | empty | CPU threads of audio.cpp. Empty: 2 on a GPU, the number of CPUs (at most 8) on the CPU. |
| `VK_DEVICE` | `0` | Vulkan device index for TTS |

## Conversation agent (LLM)

Set `LLM_HF_REPO` or `LLM_MODEL_FILENAME`, not both. With neither, llama-server does not start. [llm.md](llm.md) explains the models.

| Variable | Default | Purpose |
|---|---|---|
| `LLM_HF_REPO` | empty | `<user>/<repo>[:QUANT]`. llama-server downloads the model into `/models/llm/hf` at the first start. |
| `LLM_MODEL_FILENAME` | empty | Model file that is already in `/models/llm` |
| `LLM_FAMILY` | empty | `ling3`, `minicpm5`, `lfm3`, `qwen35` or `granite4`. Selects the sampling values and, for `ling3`, the patched chat template. Empty detects the family from the model name. |
| `LLM_MODEL_NAME` | From the file or repo | Model name that Home Assistant shows |
| `LLM_ENGINE` | `auto` | The program that runs the model. `auto` uses ik_llama.cpp when the model runs on the CPU, the model is one that [llm.md](llm.md#engines-llamacpp-and-ik_llamacpp) lists, and the CPU has AVX2 and FMA. In every other case it uses llama.cpp. `ik` uses ik_llama.cpp for any model on the CPU. `llamacpp` always uses llama.cpp. |
| `IK_LLAMA_SERVER` | `/opt/ik_llama.cpp/llama-server` | Path of the ik_llama.cpp server |
| `LLM_DEVICE` | `none` | `none` runs the LLM on the CPU, which was faster than an Intel iGPU in the tests. `Vulkan0` uses the first GPU. |
| `LLM_GPU_LAYERS` | `auto` | Layers on the GPU. `auto` fits the model to the free memory. |
| `LLM_CTX` | `16k` | Context size: `16k`, `32k`, `64k`, `128k` or `256k`. A Home Assistant prompt with all tools has 4,500 to 8,000 tokens, so 16k leaves room for a conversation and search results. Set more for long conversations. `256k` is only for `ling3` (YaRN rope scaling) and `lfm3`. |
| `LLM_REASONING` | `on` | Thinking mode: `on` or `off` |
| `LLM_REASONING_BUDGET` | Per family: `64` for `lfm3`, `128` for `ling3` and `minicpm5`, `512` for the others | Maximum thinking tokens per reply. `-1` removes the limit. The defaults are measured, see [llm.md](llm.md#speed-settings-per-family). |
| `LLM_MAX_TOKENS` | `1024` | Limit for the tokens of one reply (`--n-predict`), thinking included. Without a limit, one request can fill the whole context and hold the only slot for many minutes. `0` removes the limit. With llama.cpp, a client that sends `max_tokens` overrides it. ik_llama.cpp cuts a larger `max_tokens` of a client to this limit and logs a warning. |
| `LLM_API_KEY` | empty | Empty accepts any key. With a value, `/llm/...` accepts only `Authorization: Bearer <key>`. llama-server itself listens on 127.0.0.1 without a key. |
| `LLM_EXTRA_ARGS` | empty | More llama-server arguments, for example `--n-cpu-moe 8`. They come last and override the defaults, also the family defaults (sampling, thinking budget). On a GPU (`LLM_DEVICE=Vulkan0`), set `-fa off` (flash attention off). This is a strong recommendation: with flash attention on, an Intel iGPU prefilled Ling-3.0-tiny 3.7 times slower (79 against 294 tokens/s). For Granite and MiniCPM5, it made no difference. See [igpu-backends.md](igpu-backends.md). |
| `LLM_SLOT_CACHE` | `on` | Keeps the prompt cache across restarts in `/models/llm/slots`. `off` disables it. |
| `LLM_TEMPLATE_FIX` | `on` | For `ling3`, `lfm3` and `minicpm5`: patch the chat template from the model file so that no new thinking starts after a tool result. Ling otherwise often returns empty answers, and LFM3 and MiniCPM5 need about twice as long. `off` uses the template unchanged. See [llm.md](llm.md#the-tool-result-fix-of-the-chat-templates). |
| `LLM_RETRY_EMPTY` | `on` | Applies when `LLM_REASONING=on`. If a chat reply has no text and no tool call, the hub repeats the request once with thinking off (`chat_template_kwargs.enable_thinking=false`). Ling sometimes writes its tool call as text into its thinking, and Home Assistant then answers "Unable to get response". `off` passes such a reply on. See [llm.md](llm.md#empty-replies-and-the-repeat). |
| `LLM_DEFER_TOOLS` | `off` | Only for `LLM_FAMILY=lfm3`. `on` leaves the timer, media control and broadcast tools of Home Assistant out of the prompt until the model searches for them with `search_tools`, which the proxy answers. A comma list of tool name patterns with `*` sets other tools. The prompt is about 2,100 tokens shorter, so a full prefill is about 20 % faster, but the model picks the right tool less often. See [llm.md](llm.md#deferred-tools-lfm3-off-by-default). |
| `LLM_AREA_IN_USER` | `on` | Home Assistant writes "You are in area X (floor Y) and all generic commands ... should target this area." into the system message, before the tools. It differs for each satellite. With `on`, the proxy moves that line to the front of the last user message, so the system message and the tools are the same for every satellite and one cached prompt serves them all. `off` sends the request as it is. See [llm.md](llm.md#one-prompt-cache-for-all-satellites). |
| `HF_TOKEN` | empty | Token for gated Hugging Face repos |

## Web search

| Variable | Default | Purpose |
|---|---|---|
| `SEARCH_ENABLED` | `off` | `on` loads SearXNG (in process) and offers the MCP tool `web_search` |
| `SEARCH_LANGUAGE` | `en` | Language of the results, for example `de`. Empty gives all languages. |

## YouTube search

| Variable | Default | Purpose |
|---|---|---|
| `YOUTUBE_ENABLED` | `on` | `off` turns `/youtube/search` off |
| `YOUTUBE_LANGUAGE` | `en` | Language of titles (`hl`) |
| `YOUTUBE_REGION` | `DE` | Region of the results (`gl`) |
| `YOUTUBE_CLIENT_VERSION` | `2.20261030.00.00` | Web client version that the server reports to YouTube |

## Jellyfin search

Both `JELLYFIN_URL` and `JELLYFIN_API_KEY` turn on `/jellyfin/search`. [search.md](search.md#jellyfin-search) explains it.

| Variable | Default | Purpose |
|---|---|---|
| `JELLYFIN_URL` | empty | Address of the Jellyfin server, for example `http://jellyfin.local:8096` |
| `JELLYFIN_API_KEY` | empty | API key from Jellyfin (Dashboard > API Keys) |
| `JELLYFIN_USER` | empty, required with the two above | The default user for the next episode and the resume position. A user with an open session on the TV box (`&devices=`) or `&user=` in the request wins ([search.md](search.md#jellyfin-search)). |

## Media index

`MEDIA_INDEX=on` adds semantic and typo-tolerant search to `/jellyfin/search`. [media-index.md](media-index.md) explains it and lists all its variables: `MEDIA_INDEX_DIR`, `MEDIA_INDEX_EPISODES`, `EMBED_MODEL`, `EMBED_MODEL_URL`, `EMBED_DIMS`, `EMBED_THREADS`, `MEDIA_MIN_SCORE`, `MEDIA_MIN_MARGIN` and `LLAMA_LIB`.

## Build arguments

The Dockerfile bakes models and pins versions with these arguments. `docker-bake.hcl` and the CI workflow pass them on.

| Argument | Default | Purpose |
|---|---|---|
| `STT_MODEL_URL` | `.../mudler/parakeet-cpp-gguf/resolve/main/ctc-0.6b-q8_0.gguf` | STT model to download |
| `STT_MODEL_FILENAME` | `parakeet-ctc-0.6b-q8_0.gguf` | File name of the baked STT model |
| `STT_MODEL_NAME` | `parakeet-ctc-0.6b` | Default of the variable `STT_MODEL_NAME` |
| `TTS_MODEL_URL` | `.../PocketTTS-GGUF/english/pocket-tts-english-q8_0.gguf` | TTS model to download |
| `TTS_MODEL_FILENAME` | `pocket-tts-english-q8_0.gguf` | File name of the baked TTS model |
| `TTS_VOICE_URL` | `.../PocketTTS-GGUF/english/embeddings/alba.safetensors` | Voice embedding to download |
| `TTS_VOICE_FILENAME` | `alba.safetensors` | File name of the baked voice |
| `TTS_LANGUAGE`, `TTS_MODEL_ID`, `TTS_VOICE_ID` | `english`, `pocket-tts`, `alba` | Defaults of the matching variables |
| `LLM_MODEL_URL` | empty | LLM file to bake into the image. Empty bakes none. |
| `LLM_MODEL_FILENAME` | empty | File name of the baked LLM |
| `LLM_FAMILY` | empty | Default of the variable `LLM_FAMILY` |
| `LLAMACPP_BUILD` | `b13753` | llama.cpp release that the image contains |
| `IKLLAMA_COMMIT` | `4502d8ede3013217de369d95cf4f34457e0fab95` | ik_llama.cpp commit that the image builds, with the patches of `patches/ik_llama.cpp` |
| `SEARXNG_COMMIT` | `34c191342322802232b0769e07c3bf5c48e22a93` | SearXNG commit that the image contains |
| `AUDIOCPP_COMMIT` | `b9cd5577d44068dba330c61a09f83f6626ba8d07` | audio.cpp commit that the image builds |
| `PARAKEET_VERSION` | `v0.6.1` | parakeet.cpp release that the image contains |
| `HUSH_COMMIT` | `9f6414e91461a8f4bdf9840c0cdcdcb7da986339` | Hush commit that the image builds `libweya_nc.so` from |
| `HUSH_MODEL_REVISION` | `a55d932cbf6344d284ac985f21e7f6e5bc4d38a5` | Revision of `weya-ai/hush` on Hugging Face for the model bundle |
| `HUSH_MODEL_SHA256` | `45632ccaa82b71bb743d6caa7c78e983fe2f2790a3af7f6ec48e6ed7ba085df6` | SHA-256 of the model bundle. The build fails if the download differs. |
| `RUST_VERSION` | `1.99.1` | Rust toolchain of the build. Keep it the same as in `rust-toolchain.toml`. |

The full STT and TTS URLs start with `https://huggingface.co/`. The TTS URLs are in the repo `audio-cpp/audio.cpp-gguf`.

```bash
docker buildx bake final --set '*.args.STT_MODEL_URL=<url>' --set '*.args.STT_MODEL_FILENAME=<file>'
```
