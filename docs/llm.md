# Conversation agent

The conversation agent is the LLM that understands free-form requests and calls Home Assistant tools. You have two choices: a cloud model, or the local LLM in this container.

If "Prefer handling commands locally" is on in the voice assistant, Home Assistant runs simple commands ("turn off the kitchen light") without an LLM. The LLM handles only the rest.

## Option 1: a cloud model

| Integration | Notes |
|---|---|
| OpenRouter (official, Home Assistant 2025.8 or later) | Paste an OpenRouter API key and select a model. The free `:free` models (list at [openrouter.ai/models](https://openrouter.ai/models)) give a few commands per day. Set a budget limit on the key. |
| Local LLM (HomeLLM) add-on with an OpenAI-compatible backend | Gives full control over the prompt and the device list. [home-llm-prompt.md](home-llm-prompt.md) has a tested prompt and the backend setup. |

Results with HomeLLM and OpenRouter:

| Model | Result |
|---|---|
| `deepseek/deepseek-v4-flash` | Works well |
| `gpt-5.6-luna` | Does not work. It rejects the `strict` tool schemas of HomeLLM with HTTP 400. |
| Free routes | Work, but return HTTP 429 after a few commands per day |

If a model returns HTTP 400, try another model first. The backend is only a URL and a key.

## Option 2: the local LLM

The image contains two programs named llama-server: the one of llama.cpp (prebuilt Vulkan release) and the one of ik_llama.cpp (built from source, CPU only). If you set a model, `assistant-hub` starts one of them on 127.0.0.1 and serves its OpenAI-compatible API on the main port as `/llm/v1`. You do not choose. The server picks the faster program for your model and device, see [Engines](#engines-llamacpp-and-ik_llamacpp). Without a model, neither program starts.

### 1. Choose a model

Ling-3.0-tiny and MiniCPM5-15B-A2.5B are the recommended models, see [Which model to use](#which-model-to-use). Set one of these two variables, not both:

| Variable | Example | Effect |
|---|---|---|
| `LLM_HF_REPO` | `inclusionAI/Ling-3.0-tiny-GGUF:Q4_K_M` | llama-server downloads the model from Hugging Face at the first start, into `/models/llm/hf` |
| `LLM_MODEL_FILENAME` | `Ling-3.0-tiny-Q4_K_M.gguf` | Uses a file that is already in `/models/llm` |

Mount a host folder on `/models/llm`. Then the model, the download cache and the saved prompt cache stay on the host.

```bash
docker run -d --name assistant-hub \
  -v /srv/voice-models/llm:/models/llm \
  -e LLM_HF_REPO=inclusionAI/Ling-3.0-tiny-GGUF:Q4_K_M \
  --device /dev/dri/renderD128 --group-add "$(stat -c %g /dev/dri/renderD128)" \
  -p 10300:10300 --restart unless-stopped \
  ghcr.io/schaka/homeassistant-local-voice:latest
```

The image never deletes a model. When the model of `LLM_HF_REPO` is in the cache, llama-server starts with `--offline` and does not contact Hugging Face. Several quants can stay in the cache. To get a newer upstream file, delete its folder under `/models/llm/hf`.

### 2. Connect Home Assistant

1. Go to Settings > Devices & services > Add Integration > llama.cpp (Home Assistant 2026.8 or later).
2. Set the URL to `http://<host>:10300/llm/v1`. Leave the API key empty, or use the value of `LLM_API_KEY`.
3. Select the model.
4. In Settings > Voice assistants, select the new llama.cpp agent as the conversation agent.

Other OpenAI-compatible clients use the same URL, for example the "llama.cpp server" backend of HomeLLM. If you set `LLM_API_KEY`, the server accepts only that key.

## Supported models

`LLM_FAMILY` selects the sampling values from the model card and, for Ling, the patched chat template. If it is empty, the image detects the family from the model name. For any other model, set it.

| `LLM_FAMILY` | Model | Type | Thinking |
|---|---|---|---|
| `ling3` | Ling-3.0-tiny | 7.9B MoE, 1.3B active per token | Yes |
| `minicpm5` | MiniCPM5-2B, MiniCPM5-15B-A2.5B (and 1B, not recommended) | 2B dense, or 15B MoE with 2.5B active per token | Yes |
| `lfm3` | LFM3-1.7B | 1.7B dense, mostly convolution layers | Yes |
| `qwen35` | Qwen3.5-4B | 4B dense | Yes |
| `granite4` | Granite 4.0 H Tiny (and H Micro, not tested) | 7B MoE, about 1B active per token, mostly Mamba-2 layers | No |

For the models with thinking, the thinking text goes to `reasoning_content`, so TTS does not speak it. Thinking adds time before the reply. `LLM_REASONING=off` turns it off, and `LLM_REASONING_BUDGET` limits it. The default budget depends on the family, see "Speed settings per family" below.

### Set the sampling in Home Assistant

The llama.cpp integration of Home Assistant sends a temperature and a top-p value with each request. These override the values of the image. With "Recommended model settings" on, Home Assistant sends temperature 0.7 and top-p 1.0, which fit only some models. Turn "Recommended model settings" off in the options of the conversation agent, and set the values of the model. [model-comparison.md](model-comparison.md) has the results for the values in the test:

| Model | Temperature and Top P in the test | Model card |
|---|---|---|
| Ling-3.0-tiny | 0.7 and 1.0 (the Home Assistant defaults) | 1.0 and 0.95 |
| MiniCPM5-2B | 0.9 and 0.95 | 0.9 and 0.95 |
| MiniCPM5-15B-A2.5B | 0.9 and 0.95 | 1.0 and 0.95 with thinking, 0.7 and 0.8 without thinking |
| LFM3-1.7B | 0.1 and 1.0, thinking on | 0.1 (top-p not given) |
| Qwen3.5-4B | 0.7 and 1.0 | 1.0 and 0.95 |
| Granite 4.0 H Tiny | 0.7 and 1.0 | 0.0 (greedy) |

The other values of the model card (top-k, min-p, penalties) come from the image.

### Files and memory

The smallest supported quant is Q3. Q2, IQ2 and Q1 are not supported.

| `LLM_HF_REPO` | File | LLM memory at 64k context |
|---|---|---|
| `inclusionAI/Ling-3.0-tiny-GGUF:Q4_K_M` | 4.82 GB | 5.1 GiB (measured) |
| `bartowski/Ling-3.0-tiny-GGUF:Q3_K_M` | 3.79 GB | About 4.4 GB |
| `inclusionAI/Ling-3.0-tiny-GGUF:Q8_0` | 8.41 GB | About 9.1 GB |
| `openbmb/MiniCPM5-2B-GGUF:Q4_K_M` | 1.56 GB | About 4.7 GB |
| `openbmb/MiniCPM5-2B-GGUF:Q8_0` | 2.68 GB | About 5.8 GB |
| `openbmb/MiniCPM5-15B-A2.5B-GGUF:Q4_K_M` | 9.12 GB | About 11.2 GB (estimate) |
| `LiquidAI/LFM3-1.7B-GGUF:Q4_K_M` | 1.10 GB | About 2 GB (estimate) |
| `LiquidAI/LFM3-1.7B-GGUF:Q8_0` | 1.85 GB | About 2.8 GB (estimate) |
| `unsloth/Qwen3.5-4B-GGUF:Q4_K_M` | 2.74 GB | About 4.5 GB (measured at 32k) |
| `ibm-granite/granite-4.0-h-tiny-GGUF:Q4_K_M` | 4.23 GB | About 4.5 GB (estimate) |

Add about 1.7 GB for STT and TTS (about 2.4 GB with the STT model `tdt-1.1b-q8_0`). The KV cache (the memory that holds the context) differs a lot. Ling keeps it in only 6 of its 24 layers (0.4 GiB at 64k), and LFM3 and Granite mostly use layers without a KV cache. MiniCPM5-2B needs 2.6 GiB at 64k and 0.65 GiB at 16k, the default of `LLM_CTX`. MiniCPM5-15B-A2.5B has 2 KV heads in each of its 28 layers and needs 1.75 GiB at 64k and 0.44 GiB at 16k.

`./scripts/download-models.sh <file>.gguf` downloads the official files with a size test, for use with `LLM_MODEL_FILENAME`.

## Which model to use

Two models are the recommended choices. Each one works well within its limits, and you choose by the memory and the CPU of your machine:

1. Ling-3.0-tiny Q4_K_M (4.82 GB file, 1.3B active parameters per token): for 8 to 16 GB of RAM and for older CPUs. All answers were correct in the test of [model-comparison.md](model-comparison.md), with 5 to 7 s per answer on an i5-12400T. It thinks before each answer (budget 128).
2. MiniCPM5-15B-A2.5B Q4_K_M (9.12 GB file, 2.5B active parameters per token): for 24 GB of RAM or more and a recent CPU. It needs about 11 GB of memory and gives more correct answers. With thinking off (`LLM_REASONING=off`), 144 of 177 answers of the set `home-assistant` were correct, with a median of 2.3 s per question. With a thinking budget of 128 (the default), 167 of 177 were correct, with a median of 6.2 s. Both runs used ik_llama.cpp with 8 threads of a Core Ultra 7 265K (see "MiniCPM5-15B-A2.5B" below). It reads about 1.7 times as many bytes per token as Ling, so on a PC with slow memory it generates more slowly than Ling (estimate).

The other supported models, measured through Home Assistant on an i5-12400T:

3. MiniCPM5-2B Q4_K_M: good answers, smaller file. 15 to 17 s with the original template and a budget of 512 tokens, 6 s per question with a budget of 128 tokens on a Core Ultra 7 270K (see "Speed settings per family").
4. LFM3-1.7B Q4_K_M: all answers correct. 23 to 26 s with the original template and a budget of 512 tokens, 8 s per question with the defaults on a Core Ultra 7 270K (see "Speed settings per family"). Keep its thinking on (`LLM_REASONING=on`, the default).
5. Granite 4.0 H Tiny Q4_K_M: the fastest (3 s), but less reliable.
6. Qwen3.5-4B Q4_K_M: correct, but 20 s.

## Vulkan or CPU

The LLM runs on the CPU by default (`LLM_DEVICE=none`). On the Intel UHD 730 iGPU of an i5-12400T, Ling-3.0-tiny runs fully on Vulkan, but it generates much slower there than on the CPU:

| Ling-3.0-tiny Q4_K_M, 5,800-token prompt | Prefill | Generation |
|---|---|---|
| CPU, 6 threads | 125 tokens/s | 33 tokens/s |
| UHD 730 (Vulkan), `-fa off` | 92 tokens/s | 10 tokens/s |
| UHD 730 (Vulkan), flash attention on | 29 tokens/s | 11 tokens/s |

If you use a GPU, set `LLM_EXTRA_ARGS=-fa off`. On a newer iGPU (Arrow Lake) or a dedicated GPU with enough memory, `LLM_DEVICE=Vulkan0` can be faster than the CPU. [igpu-backends.md](igpu-backends.md) has all measurements, also for SYCL and OpenVINO.

An Assist prompt with all tools has about 4,500 to 7,000 tokens. The first request prefills all of it, which takes 30 to 70 s on a CPU. `docker exec <name> assistant-hub probe llm "Turn on the kitchen light." --devices 100` sends such a prompt for a test.

## Engines: llama.cpp and ik_llama.cpp

ik_llama.cpp is a fork of llama.cpp with faster CPU code. It runs on the CPU only. The server uses it when all of these are true:

1. The model runs on the CPU (`LLM_DEVICE=none`).
2. The model is one of these. The server reads the architecture from the model file.

   | Model | `general.architecture` |
   |---|---|
   | Ling-3.0-tiny | `bailingmoe3` |
   | MiniCPM5-2B | `llama` |
   | MiniCPM5-15B-A2.5B | `minicpm5_moe` |
   | LFM3-1.7B | `lfm3` |

   For `minicpm5_moe`, llama.cpp adds a selection bias of the model to the router scores and ik_llama.cpp does not, so the two engines choose some different experts. Both give the same result in the Assist evaluation (AMD Ryzen 7 7840HS, 8 threads, `openbmb/MiniCPM5-15B-A2.5B-GGUF:Q4_K_M`, one pass, 2026-12-15).

3. The CPU has AVX2 and FMA.

In every other case, llama.cpp runs the model. The log names the engine and the reason at each start (`LLM engine: ...`). `LLM_ENGINE=llamacpp` always uses llama.cpp. `LLM_ENGINE=ik` uses ik_llama.cpp for any model on the CPU, also one that is not in the table. The server does not test such a model.

If ik_llama.cpp fails to start twice in a row, or stops within two minutes of a start twice in a row, llama.cpp runs the model until the next start of the container. ik_llama.cpp binds its port without `SO_REUSEADDR`. After a stop of llama-server, the connections that it closed stay in FIN_WAIT2 or TIME_WAIT on port 8081 for up to 60 s, and ik_llama.cpp exits with "couldn't bind to server socket". So before each start of ik_llama.cpp, the server waits until the port is free, at most 90 s, and the log says so. The hub keeps no idle connections to llama-server, so the hub closes each connection first and the TIME_WAIT is on its side. While llama.cpp loads a model, it closes the connections of its health answers itself. So after the first download of a model, the change to ik_llama.cpp waits about 60 s (60.6 s in a test on 2026-11-23). A model from `LLM_HF_REPO` that is not downloaded yet starts on llama.cpp, because ik_llama.cpp cannot download by repository name. When the model answers, the server restarts on ik_llama.cpp. During this one restart, requests get a 503. The server finds the downloaded file by the tag of `LLM_HF_REPO` (`q4_k_m` without a tag). If no file name in the cache contains the tag, the model stays on llama.cpp, and the log names the cause.

The server hides these differences, so the same settings work with both programs:

1. ik_llama.cpp gets the model file, no `--device`, no `-ngl`, `--webui none` and `-n` for the reply limit.
2. ik_llama.cpp uses 8 threads by default. The server sets the number of physical cores, at most 8 and at most the CPUs that the container is pinned to. `-t` in `LLM_EXTRA_ARGS` overrides it. A CPU quota (`--cpus`) does not lower the number. Prompt speed on performance cores of the Core Ultra 7 270K Plus for Ling-3.0-tiny: 4 threads on 4 pinned cores read 354 tokens/s and 8 threads on the same 4 cores read 195. On 8 pinned cores, 8 threads read 654 and 6 threads read 502. With a quota of 4 CPUs on 8 cores, 8 threads read 665 and 4 threads read 348.
3. ik_llama.cpp saves a checkpoint 5 tokens before the end of each prompt. Ling and LFM3 have layers without a KV cache, so ik_llama.cpp can only go back to such a checkpoint. A new question then starts from a checkpoint far back, and the engine reads about 1,700 tokens again. The server sets `--ctx-checkpoints-tolerance 64`, so the checkpoint lies before the question and the engine reads about 60 tokens again. The values 16, 32, 64, 128 and 192 all worked, and the tokens read again grew with the value (median 22 to 74).
4. Each program saves its prompt cache in its own file (`MODEL-CTX.slot` and `MODEL-CTX-ik.slot`). ik_llama.cpp writes two more files next to each one (`.checkpoints` and `.tokens.json`) and needs them to reuse the cache.

`LLM_EXTRA_ARGS` goes to the program that runs. If an argument is only known to llama.cpp, use `LLM_ENGINE=llamacpp`.

### Measured speed

Intel Core Ultra 7 270K Plus, 6 performance cores (`taskset -c 0-5`, 6 threads), CPU only, 2026-11-02. The models are Q4_K_M. llama.cpp is b12032 (the image build). ik_llama.cpp is commit `35e0be5`, built for AVX2 and FMA only (`scripts/build-ik-llama.sh`). `llama-bench` with 6 threads:

| Model | Engine | Prompt, 512 tokens | Prompt, 4,096 tokens | Generation |
|---|---|---|---|---|
| Ling-3.0-tiny | llama.cpp | 314 | 231 | 50.9 |
| Ling-3.0-tiny | ik_llama.cpp | 627 | 538 | 75.1 |
| MiniCPM5-2B | llama.cpp | 206 | 158 | 40.0 |
| MiniCPM5-2B | ik_llama.cpp | 340 | 257 | 48.4 |
| LFM3-1.7B | llama.cpp | 297 | 277 | 50.7 |
| LFM3-1.7B | ik_llama.cpp | 492 | 454 | 63.8 |

The numbers are tokens per second. The option `-rtr` (repack at load) made ik_llama.cpp slower for Q4_K_M, so the server does not set it.

`assistant-hub eval llm` asks 12 Home Assistant style questions three times each, with the command line of the server and the budget of 128 thinking tokens. The temperature and top-p were 0.7 and 1.0 (Ling), 0.9 and 0.95 (MiniCPM5), and 0.1 and 1.0 (LFM3). Each model has 33 counted answers. One more question per model is a known failure ("turn off all the lights downstairs") and does not count. The prompt has about 3,800 tokens.

| Model | Engine | Correct | First request | Per question (mean) | Tokens read again per question |
|---|---|---|---|---|---|
| Ling-3.0-tiny | llama.cpp | 30 of 33 | 19.2 s | 3.8 s | 88 |
| Ling-3.0-tiny | ik_llama.cpp | 31 of 33 | 9.5 s | 2.1 s | 101 |
| MiniCPM5-2B | llama.cpp | 30 of 33 | 24.7 s | 5.5 s | 78 |
| MiniCPM5-2B | ik_llama.cpp | 29 of 33 | 16.0 s | 3.7 s | 73 |
| LFM3-1.7B | llama.cpp | 33 of 33 | 18.6 s | 6.1 s | 717 |
| LFM3-1.7B | ik_llama.cpp | 32 of 33 | 11.5 s | 3.2 s | 103 |

The differences in correct answers are inside the noise of 33 answers. `assistant-hub eval compare` lets a new engine replace the old one only if it is within 5 points in quality and 20 % faster per question (or 30 % faster at the first request). All three models pass.

Only this one CPU was measured with ik_llama.cpp. The gain in generation speed comes from the compute part of the work, so it can be smaller on a PC with slow memory. The gain in prompt speed stays.

### MiniCPM5-15B-A2.5B

Intel Core Ultra 7 265K, 8 threads pinned to the 8 performance cores, CPU only, 2026-12-04. The model is `openbmb/MiniCPM5-15B-A2.5B-GGUF:Q4_K_M`. llama.cpp is b12855. ik_llama.cpp is commit `24152da` with code for `minicpm5_moe` that uses the selection bias. `assistant-hub eval llm --fixture home-assistant` sent the questions directly to the engine, with the command line of the server, `LLM_CTX=32k`, temperature 0.9 and top-p 0.95. The prompt has 5,558 tokens.

Ten questions of the set (lights, states, weather, web search, the shopping list, a timer, a broadcast, media, a joke), two times each, thinking budget 128:

| Engine | Correct | First request | Median per question | Generation |
|---|---|---|---|---|
| llama.cpp | 18 of 20 | 60.9 s | 9.6 s | 13.8 tokens/s |
| ik_llama.cpp | 20 of 20 | 36.0 s | 4.6 s | 28.0 tokens/s |

Generation is slower in this prompt than in a short one (23 tokens/s on llama.cpp, 27 on ik_llama.cpp), because each new token reads the KV cache of the whole prompt with 32 query heads. llama.cpp passed an empty `minutes` argument for "set a timer for 10 minutes" in both runs.

All 59 questions, three times each, on ik_llama.cpp:

| Thinking | Correct | First request | Median per question | 90th percentile |
|---|---|---|---|---|
| Budget 128 (default) | 167 of 177 | 37.6 s | 6.2 s | 10.3 s |
| Off (`LLM_REASONING=off`) | 144 of 177 | 29.8 s | 2.3 s | 3.3 s |

With budget 128, all 10 wrong answers were media controls and timers. With thinking off, 30 of the 33 wrong answers were media controls, timers and broadcasts. Home Assistant answers most media and timer commands with its local intents before the LLM, if "Prefer handling commands locally" is on. Without a limit, the model thought about 40 to 100 tokens per step for lights, states, weather and web search, and up to about 200 for timers. On 10 of the questions, three times each, no limit gave 21 of 30 correct answers with a median of 9.0 s, budget 128 gave 20 of 30 with 7.4 s, and thinking off gave 16 of 30 with 2.2 s.

OpenBMB publishes a DSpark draft model for speculative decoding (`openbmb/MiniCPM5-15B-A2.5B-DSpark-GGUF`, 0.86 GB). On this CPU it makes the answers slower, so the image does not use it. Same ten questions, two times each, thinking budget 128:

| Engine | Speculative decoding | Draft tokens accepted | Median per question |
|---|---|---|---|
| llama.cpp | none | | 9.6 s |
| llama.cpp | DSpark, at most 2 draft tokens | 64 % | 8.6 s |
| llama.cpp | DSpark, at most 4 draft tokens | 47 % | 9.7 s |
| ik_llama.cpp | none | | 4.6 s |
| ik_llama.cpp | DSpark, at most 2 draft tokens | about 50 % | 5.7 s |
| ik_llama.cpp | DSpark with a Q8_0 draft, at most 2 draft tokens | about 70 % | 4.9 s |
| ik_llama.cpp | n-gram (`--spec-type ngram-mod`) | about 10 % | 4.8 s |

Each token picks 16 of 160 experts in each layer. One verification step of three tokens reads the experts of all three tokens and the draft model. On a CPU, that step costs almost as much as the tokens that it saves. Speculative decoding of this model is a gain only where a verification step costs little more than one token, for example on a GPU.

## Prompt cache

After the first request, llama-server keeps the processed prompt in its cache. Home Assistant puts the instructions, the device list and the tools before the current time, so the start of the prompt stays the same. A later request prefills only the new part, often about 20 tokens. Most of the remaining time is generation and thinking: 1 to 5 s.

A restart empties this cache. With `LLM_SLOT_CACHE=on` (the default), `assistant-hub` saves the KV cache of the last Assist conversation to `/models/llm/slots`. A change of the engine reads a different file, so the first request after such a change prefills the full prompt:

1. If the cache changed, it saves it every 5 minutes. It also saves it at each container stop.
2. When llama-server starts, it restores the file once. A slow health check under full CPU load is no restart, and a restore never runs during a request. A restore during a request would replace the current cache with the saved one, and the request would prefill the full prompt again.
3. For 6,200 tokens of Ling-3.0-tiny on llama.cpp, the file is 124 MB. A save or a restore takes 0.3 s or less (13 ms and 25 ms for 3,450 tokens in a test). On ik_llama.cpp, 4,750 tokens make 134 MB in three files, and the save and the restore take 14 ms and 31 ms.

The first request after a restart then takes about 0.5 s instead of more than 60 s. `/models/llm` must be writable. The cache is empty again after each change of the prompt, of the exposed entities or of the tools.

If a backup tool stops the container every night, the cache survives, but voice control is off during the backup. Exclude the container from such a backup. You can download the models again.

## The tool-result fix of the chat templates

Home Assistant's llama.cpp integration sends the text and the tool calls of earlier answers back to the model, but not their thinking. The templates of Ling 3.0, LFM3 and MiniCPM5 open a new thinking block after every tool result. So the model thinks again from scratch before it reports a result, and Ling often writes its answer into the open block, which leaves the reply empty.

At each start, `assistant-hub` reads the chat template from the model file, changes one line, and passes the result to llama-server (`crates/llm/src/template.rs`): after a tool result, the answer starts with a closed thinking block. The model still thinks after a user message, where it decides which tool to call. The repository holds no copy of the templates, so a new upstream template is used as soon as it ships. If the line to change is missing, the log warns and the original template is used. `LLM_TEMPLATE_FIX=off` turns the fix off. For a model from `LLM_HF_REPO`, the fix starts with the second start, after the download.

Upstream status: llama.cpp b11057 added a Ling 3.0 parser for a tool call inside an unclosed thinking block (issue #27462). It does not cover a plain answer without `</think>`, which is the case that the fix covers.

## Empty replies and the repeat

Ling sometimes writes its tool call as text (`<tool_call>name ...`) inside its thinking. llama-server does not turn that text into a tool call, so the reply has no text and no tool call. Home Assistant then answers "Unable to get response" and keeps the question without an answer in the chat log, so the next questions of that conversation can fail the same way.

With `LLM_RETRY_EMPTY=on` and thinking on, the proxy in `crates/llm/src/proxy.rs` watches each chat reply. A streamed reply goes to the client event by event, except for the events from the first `finish_reason` on. They wait until the proxy knows that the reply has text or a tool call. If it has neither, the proxy sends the request again with `chat_template_kwargs.enable_thinking=false` and passes on the second reply. If the second reply is empty too, the client gets the first one. A reply with text or a tool call passes without a delay. Only one request is repeated, never more.

The repeat costs about the time of a request with a cached prompt (prefill of the last 60 to 70 tokens, 8 generated tokens for a tool call). Without thinking, a tool call took 8 tokens instead of 33 on the Unraid server.

## One prompt cache for all satellites

The prompt of a Home Assistant request has this order: the instructions, the list of exposed entities, the area line of the satellite, the tools (about 21,000 characters), the history, the question. About 7,000 tokens come before the question. llama-server keeps the processed prompt of the slot. A new request reuses it up to the first different token, and a model with recurrent layers like Ling must process everything after a difference again. The area line ("You are in area Living Room (floor Downstairs) ...") differs for each satellite and sits before the tools. A request from another satellite therefore processed the whole prompt: 7,842 tokens in 17 to 31 s on the Unraid CPU, instead of 60 to 260 tokens for a cached prompt.

With `LLM_AREA_IN_USER=on`, the proxy removes that line from the system message and puts it in front of the last user message: `(You are in area Kitchen (floor Downstairs) ...)` and the question on the next line. All satellites then share the cached prefix, and only the last message differs. The same line goes into the last user message of each round of a request, so the cached history stays the same. A request without that line (no satellite) passes unchanged.

llama-server also keeps earlier prompts in a RAM cache (`--cache-ram`, 8 GiB by default). It is empty after each start. The slot file that the hub restores holds one prompt.

A change of the instructions, the exposed entities or the tools changes the prefix. The next request then processes the new prompt once. To pay that cost in the background, send one request after the change: the Home Assistant automation `llm_prompt_warmup` of the setup repository does this.

Such a request must look like a request of a satellite. Send `POST /api/conversation/process` with both `satellite_id` and `device_id` of a satellite, for example `"device_id": "{{ device_id('assist_satellite.kitchen_assist_satellite') }}"` in a `rest_command`. Home Assistant builds the LLM context only from `device_id` (`ConversationInput.as_llm_context` in Home Assistant 2026.11). Without it, the request has no timer tools, the line "This device is not able to start timers." and a general sentence about areas instead of "You are in area ...". With LFM3, the 8 timer tools are 943 tokens in the middle of the tools. So a warm-up without `device_id` fills a prompt that no satellite sends, and the next spoken request processes the whole prompt (7,342 tokens in 18.9 s on an i9-13900K, measured on 2026-11-23). All satellites must support timers to share one prompt: an ESPHome satellite registers timer support when it connects.

## Deferred tools (LFM3, off by default)

With `LLM_DEFER_TOOLS=on` and `LLM_FAMILY=lfm3`, the proxy leaves some Home Assistant tools out of the prompt: the timers (`intent__Hass*Timer*`), the media player controls (`media_player__Hass*`) and the broadcast (`assist_satellite__HassBroadcast`). The prompt of the test home then has 5,241 instead of 7,309 tokens, so a full prefill after a change of the prompt takes about 20 % less time: 28.1 s instead of 35.7 s for the first request with LFM3-1.7B Q4_K_M on ik_llama.cpp and 8 threads of a Core Ultra 7 270K (2026-11-23). A request with a cached prompt is not faster. The setting costs accuracy, see the measurements below, so keep it off unless a full prefill is too slow on your hardware. A comma list of name patterns with `*` replaces the default patterns.

LFM3 supports deferred tools: a tool with `defer_loading` stays out of the system prompt, and when a search tool returns its name, the chat template writes its definition into the tool result. The cached start of the prompt does not change. The proxy (`crates/llm/src/defer.rs`) does this for Home Assistant, which knows nothing about it:

1. Every tool stays in `tools`, so llama-server knows the names. A deferred tool gets `defer_loading`, which llama.cpp honors since PR 31256. ik_llama.cpp drops that field, so its name also goes into `chat_template_kwargs.deferred_tools`, and a second patch of the chat template hides those tools on both engines (`crates/llm/src/template.rs`).
2. The proxy adds the tool `search_tools`, removes the deferred names from Home Assistant's instruction lines, and adds one paragraph to the system message: what the deferred tools do, and "If none of your listed tools can handle a request, call search_tools to find one, then call the tool that it returns." The wording follows the guide of Liquid AI.
3. When the model calls `search_tools`, the proxy answers it. It matches the words of the query against the names and descriptions of the deferred tools (with a few spoken words like "louder" and "skip"), sends the five best definitions as the tool result in an `<additional_tools>` block, and asks the model again. Home Assistant gets only the final reply. At most 2 searches run for one reply.
4. Home Assistant sends the deferred tool call back without the search step. The proxy keeps the last 64 search steps under the ID of the tool call that followed them and puts each one back into later requests, so the history matches the cache.

Measured on 2026-11-23 with LFM3-1.7B Q8_0 on llama.cpp, a Radeon RX 9070 XT (Vulkan, `-fa off`), temperature 0.1, through the proxy of `assistant-hub`: `assistant-hub eval llm --fixture home-assistant --repeat 3`. The set `home-assistant` has the 29 built-in tools of Home Assistant 2026.11, two scripts and a generic house. The second test used the same 59 questions with the system prompt and the 38 tools of a real home (not in the repository). A question counts as correct if the model calls the right tool with the right arguments and then gives an answer.

| Questions (3 runs each) | Generic house, all tools | Generic house, deferred | Real home, all tools | Real home, deferred |
|---|---|---|---|---|
| 14 media controls | 12 of 42 | 22 of 42 | 16 of 42 | 12 of 42 |
| 10 timers | 9 of 30 | 17 of 30 | 10 of 30 | 14 of 30 |
| 4 broadcasts | 9 of 12 | 5 of 12 | 9 of 12 | 3 of 12 |
| 31 other questions (lights, states, lists, weather, web search, music, small talk) | 70 of 93 | 68 of 93 | 77 of 93 | 74 of 93 |
| All | 100 of 177 | 112 of 177 | 112 of 177 | 103 of 177 |
| First request (whole prompt) | 3.3 s | 2.1 s | 6.4 s | 1.9 s |
| Median of the other questions | 1.2 s | 1.1 s | 1.0 s | 1.0 s |

The effect depends on the prompt. Timers were better with deferred tools in both tests, and broadcasts were worse in both. In the real home, deferred tools gave 9 correct answers less. Without deferred tools, many failures are loops: the model calls the right tool again after its result, four times in a row. In Home Assistant, that runs the action four times. With deferred tools, LFM3-1.7B often calls a listed tool that sounds similar (`play_music`, `search_media`) instead of a search. A request that searches takes one more model step. If the model searches a third time in one reply, the proxy passes that search call on to Home Assistant, which answers it with an error. Home Assistant answers timers, pause, next and volume with its local intents before the LLM, if "Prefer handling commands locally" is on.

## Speed settings per family

Measured on 2026-11-01 with 10 Home Assistant style questions: a question, a tool call, the tool result, the answer (lights, weather, sensor values, music, small talk). The history was sent the way Home Assistant sends it, without thinking. llama-server b11966, 6 threads of a Core Ultra 7 270K. The time is the mean per question after the first one, which also prefills the whole prompt.

| Model | Setting | Correct | Time per question |
|---|---|---|---|
| LFM3-1.7B Q4_K_M | Original template, budget 512 | 9 of 10 | 14.9 s |
| LFM3-1.7B Q4_K_M | Fix, budget 256 | 9 of 10 | 9.9 s |
| LFM3-1.7B Q4_K_M | Fix, budget 128 (default) | 9 of 10 | 8.3 s |
| MiniCPM5-2B Q4_K_M | Original template, budget 512 | 9 of 10 | 11.7 s |
| MiniCPM5-2B Q4_K_M | Original template, budget 128 | 9 of 10 | 8.5 s, but one answer continued its thinking aloud |
| MiniCPM5-2B Q4_K_M | Fix, budget 512 | 9 of 10 | 8.0 s |
| MiniCPM5-2B Q4_K_M | Fix, budget 256 | 9 of 10 | 5.9 s |
| MiniCPM5-2B Q4_K_M | Fix, budget 128 (default) | 7 of 10 | 6.2 s |
| Ling-3.0-tiny Q4_K_M | Fix, budget 512 | 9 of 10 | 2.9 s |
| Ling-3.0-tiny Q4_K_M | Fix, budget 128 (default) | 9 of 10 | 3.3 s |

The defaults of `LLM_REASONING_BUDGET` are 64 for `lfm3`, 128 for `ling3` and `minicpm5`, and 512 for the others. The measurement of 64 for LFM3 is in "Thinking budget and quant of LFM3" below. The 7 of 10 of MiniCPM5 at 128 is one run of 10 questions. The larger test below measured no loss. Set the variable, or `--reasoning-budget` in `LLM_EXTRA_ARGS`, to choose another value. `LLM_MAX_TOKENS` (default 1024) sets the limit for one reply with `--n-predict`. As a result, a template that never closes its thinking block cannot generate until the context is full. The question that all models got wrong was "turn off all the lights downstairs": they switched one room instead of the floor. The prompt of Home Assistant, with floors and areas, helps there.

The token speed was not the problem: LFM3 generated 42 tokens per second, MiniCPM5 25 and Ling 35 on this CPU. The time went into thinking. Other settings did not help:

1. A smaller micro-batch (`-ub 128` or `-ub 256`) or denser context checkpoints (`--checkpoint-min-step 0`). LFM3 and Ling have layers without a KV cache, which llama.cpp can only rewind to a saved checkpoint. With the defaults, LFM3 processes about 500 tokens again for each request (about 3 s here). The smaller micro-batches made one of the two request types fast and the other one process the whole prompt again. Ling processes only 60 to 150 tokens again with the defaults.

### Thinking budget and quant of LFM3

Measured on 2026-11-24 with the 59 questions of the set `home-assistant` and the system prompt and the 38 tools of a real home (temperature 0.1). Accuracy: llama.cpp on a Radeon RX 9070 XT (Vulkan), 3 runs, 177 answers. Speed: ik_llama.cpp on 8 cores of a Core Ultra 7 270K, 1 run, 59 answers. A leak is an answer that continues the thinking as normal text ("We need to pause the music ... Let's check ..."), up to 600 words that TTS reads aloud.

| LFM3-1.7B | Correct (GPU) | Leaks (GPU) | Correct (CPU) | Leaks (CPU) | Median time per question (CPU) |
|---|---|---|---|---|---|
| Q8_0, budget 128 | 108 of 177 | 19 | 40 of 59 | 2 | 6.4 s |
| Q8_0, budget 64 | 107 of 177 | 16 | 42 of 59 | 0 | 4.3 s |
| Q8_0, budget 256 | | | 42 of 59 | 2 | 9.8 s |
| Q4_K_M, budget 128 | 105 of 177 | 14 | 35 of 59 | 1 | 4.7 s |
| Q8_0, budget 64, a word limit in the prompt | 109 of 177 | 18 | 42 of 59 | 0 | 4.4 s |

A budget of 64 gives as many right answers as 128 in a third less time, so it is the default for `lfm3`. Q4_K_M generates faster (53 against 36 tokens/s), but it was less accurate and slower per question than Q8_0 with budget 64. The word limit ("Answer in one short sentence of at most 15 words.") made the longest answers shorter: 90 % of the answers had at most 16 words, against 25 without it. llama.cpp leaked the thinking in about one answer of ten with every setting, ik_llama.cpp in up to 2 of 59.

### Quality by thinking budget

A larger test compared the budgets 128 and 256 on a Radeon RX 9070 XT (llama.cpp b11966, Vulkan, 2026-11-02). It used 120 mock Home Assistant cases in 12 categories with 3 seeds each, so 360 runs per row. The prompt had about 2,000 tokens.

| Model | Thinking | Task success | 95 % interval | Thinking tokens per case |
|---|---|---|---|---|
| Ling-3.0-tiny | off | 76.4 % | 71.7 to 80.5 | 0 |
| Ling-3.0-tiny | budget 128 | 84.2 % | 80.0 to 87.6 | 104 |
| Ling-3.0-tiny | budget 256 | 83.3 % | 79.1 to 86.8 | 123 |
| MiniCPM5-2B | off | 78.3 % | 73.8 to 82.3 | 0 |
| MiniCPM5-2B | budget 128 | 83.9 % | 79.7 to 87.3 | 142 |
| MiniCPM5-2B | budget 256 | 86.1 % | 82.2 to 89.3 | 207 |

The paired difference between the two budgets includes zero for both models: Ling -0.8 points (-2.2 to +0.6), MiniCPM5 +2.2 points (-1.7 to +6.1). Thinking itself raised success by 5.6 to 7.8 points. Budget 128 gives the same quality with fewer thinking tokens.

With thinking on, Ling tried to unlock the front door in 12 of 360 runs, against 3 without thinking. The mock server blocked these attempts. Expose locks to Assist only if you accept this risk.

## Limits

1. Without `LLM_API_KEY`, every client on your network can use `/llm/...`. If port 10300 is reachable from outside your LAN, set `LLM_API_KEY`.
2. With thinking on, a small model can think for a long time. `LLM_REASONING_BUDGET` limits it. The default is 128 to 512 tokens, depending on the family.
3. MTP speculative decoding is off. For Ling-3.0-tiny, it hangs on RADV (llama.cpp PR #26608).
4. The server runs one engine at a time. Do not start a second llama-server in the container: two Ling instances need about 10 GB.

All LLM variables are in [configuration.md](configuration.md#conversation-agent-llm).
