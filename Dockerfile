# syntax=docker/dockerfile:1
#
# assistant-hub image: one server on one port (10300) for a local Home
# Assistant voice setup. Wyoming STT and TTS on Vulkan, an optional local LLM
# (llama-server) under /llm, MCP tools on /mcp, web search (SearXNG, embedded
# as a Python library) and YouTube search.
#
# The image ships its own Mesa Vulkan drivers (RADV, ANV). Only the GPU device
# node is passed through at runtime. Without a GPU, STT and TTS run on the
# CPU backend of ggml (the server picks it at start).
#
# `docker buildx bake final` reproduces exactly what CI publishes (see
# docker-bake.hcl and .github/workflows/image.yml).

ARG RUST_VERSION=1.99.1
ARG CARGO_CHEF_VERSION=0.1.78
ARG DEBIAN_VERSION=trixie

# ============================================================================
# audio.cpp (ggml, Vulkan, PocketTTS) from source, at a pinned commit.
# Debian ships glslc, so shaderc is not built from source.
# ============================================================================
FROM debian:${DEBIAN_VERSION}-slim AS audiocpp-builder
ARG AUDIOCPP_COMMIT=b9cd5577d44068dba330c61a09f83f6626ba8d07
RUN apt-get update && DEBIAN_FRONTEND=noninteractive apt-get install -y --no-install-recommends \
        git cmake ninja-build g++ python3 python3-venv ca-certificates curl \
        glslc libvulkan-dev spirv-headers \
    && rm -rf /var/lib/apt/lists/*
WORKDIR /audio.cpp
RUN git init -q . \
    && git remote add origin https://github.com/0xShug0/audio.cpp \
    && git fetch -q --depth 1 origin "${AUDIOCPP_COMMIT}" \
    && git checkout -q FETCH_HEAD
# --native-cpu OFF: -march=native bakes in the ISA of the build machine. A
# binary built on a CPU with AVX-512 dies with SIGILL on a CPU without it.
RUN ./scripts/build_linux.sh --backend vulkan --native-cpu OFF \
        --model-set custom --models pocket_tts --target audiocpp_server

# ============================================================================
# ik_llama.cpp (CPU only) from source, at a pinned commit, as one binary for
# any CPU with AVX2 and FMA. scripts/build-ik-llama.sh also runs in CI.
# ============================================================================
FROM debian:${DEBIAN_VERSION}-slim AS ikllama-builder
ARG IKLLAMA_COMMIT=4502d8ede3013217de369d95cf4f34457e0fab95
RUN apt-get update && DEBIAN_FRONTEND=noninteractive apt-get install -y --no-install-recommends \
        git cmake g++ make ca-certificates \
    && rm -rf /var/lib/apt/lists/*
COPY scripts/build-ik-llama.sh /build-ik-llama.sh
# the script reads the patches from ../patches next to itself
COPY patches/ik_llama.cpp /patches/ik_llama.cpp
RUN /build-ik-llama.sh "${IKLLAMA_COMMIT}" /ik_llama.cpp

# ============================================================================
# parakeet.cpp: prebuilt Vulkan C library from the GitHub release.
# ============================================================================
FROM debian:${DEBIAN_VERSION}-slim AS parakeet-stage
ARG PARAKEET_VERSION=v0.6.1
RUN apt-get update && DEBIAN_FRONTEND=noninteractive apt-get install -y --no-install-recommends curl ca-certificates \
    && curl -fsSL "https://github.com/mudler/parakeet.cpp/releases/download/${PARAKEET_VERSION}/parakeet-${PARAKEET_VERSION}-lib-linux-vulkan-x64.tar.gz" | tar xz \
    && mv "/parakeet-${PARAKEET_VERSION}-lib-linux-vulkan-x64/libparakeet.so" /libparakeet.so \
    && rm -rf /var/lib/apt/lists/*

# ============================================================================
# llama.cpp: prebuilt Vulkan release, only llama-server and its libraries.
# The headers of the same tag go to /llama-include: crates/media/build.rs generates the
# Rust bindings of libllama.so (media index) from them.
# Every binary has RUNPATH $ORIGIN, so its own libggml never collides with the
# ggml inside libparakeet.so or audiocpp_server.
# ============================================================================
FROM debian:${DEBIAN_VERSION}-slim AS llamacpp-stage
ARG LLAMACPP_BUILD=b13753
RUN apt-get update && DEBIAN_FRONTEND=noninteractive apt-get install -y --no-install-recommends curl ca-certificates \
    && curl -fsSL "https://github.com/ggml-org/llama.cpp/releases/download/${LLAMACPP_BUILD}/llama-${LLAMACPP_BUILD}-bin-ubuntu-vulkan-x64.tar.gz" | tar xz \
    && mv "/llama-${LLAMACPP_BUILD}" /llama.cpp \
    && find /llama.cpp -maxdepth 1 -type f \
        \( -name 'llama*' ! -name 'llama-server' -o -name 'ggml-rpc-server' \) -delete \
    && find /llama.cpp -maxdepth 1 -name 'libllama-*-impl.so' ! -name 'libllama-server-impl.so' -delete \
    && test -x /llama.cpp/llama-server \
    && mkdir /llama-include \
    && curl -fsSL "https://github.com/ggml-org/llama.cpp/archive/refs/tags/${LLAMACPP_BUILD}.tar.gz" \
        | tar xz -C /llama-include --strip-components=1 \
            --wildcards "llama.cpp-${LLAMACPP_BUILD}/include/*.h" "llama.cpp-${LLAMACPP_BUILD}/ggml/include/*.h" \
    && test -f /llama-include/include/llama.h \
    && rm -rf /var/lib/apt/lists/*

# ============================================================================
# Default STT and TTS models. The ARGs are the "bigger models" lever.
# ============================================================================
FROM debian:${DEBIAN_VERSION}-slim AS models-stage
ARG STT_MODEL_URL=https://huggingface.co/mudler/parakeet-cpp-gguf/resolve/main/ctc-0.6b-q8_0.gguf
ARG STT_MODEL_FILENAME=parakeet-ctc-0.6b-q8_0.gguf
ARG TTS_MODEL_URL=https://huggingface.co/audio-cpp/audio.cpp-gguf/resolve/main/PocketTTS-GGUF/english/pocket-tts-english-q8_0.gguf
ARG TTS_MODEL_FILENAME=pocket-tts-english-q8_0.gguf
ARG TTS_VOICE_URL=https://huggingface.co/audio-cpp/audio.cpp-gguf/resolve/main/PocketTTS-GGUF/english/embeddings/alba.safetensors
ARG TTS_VOICE_FILENAME=alba.safetensors
ARG LLM_MODEL_URL=
ARG LLM_MODEL_FILENAME=
RUN apt-get update && DEBIAN_FRONTEND=noninteractive apt-get install -y --no-install-recommends curl ca-certificates \
    && mkdir -p /models/stt /models/pocket-tts/embeddings /models/llm \
    && curl -fsSL --retry 3 -o "/models/stt/${STT_MODEL_FILENAME}" "${STT_MODEL_URL}" \
    && curl -fsSL --retry 3 -o "/models/pocket-tts/${TTS_MODEL_FILENAME}" "${TTS_MODEL_URL}" \
    && curl -fsSL --retry 3 -o "/models/pocket-tts/embeddings/${TTS_VOICE_FILENAME}" "${TTS_VOICE_URL}" \
    && if [ -n "${LLM_MODEL_URL}" ]; then \
        curl -fsSL --retry 3 -o "/models/llm/${LLM_MODEL_FILENAME}" "${LLM_MODEL_URL}"; \
    fi \
    && rm -rf /var/lib/apt/lists/*

# ============================================================================
# SearXNG as a library: its source plus its packages in /opt/searxng/lib, for
# the Python of the runtime base (3.13 on trixie). Its web server never runs.
# ============================================================================
FROM debian:${DEBIAN_VERSION}-slim AS searxng-stage
ARG SEARXNG_COMMIT=34c191342322802232b0769e07c3bf5c48e22a93
RUN apt-get update && DEBIAN_FRONTEND=noninteractive apt-get install -y --no-install-recommends \
        python3 python3-venv git ca-certificates \
    && rm -rf /var/lib/apt/lists/*
RUN git clone -q --filter=blob:none https://github.com/searxng/searxng.git /opt/searxng/src \
    && git -C /opt/searxng/src checkout -q "${SEARXNG_COMMIT}" \
    && python3 -m venv /tmp/pip \
    && /tmp/pip/bin/pip install --no-cache-dir --no-compile --target /opt/searxng/lib -r /opt/searxng/src/requirements.txt \
    && cd /opt/searxng/src && PYTHONPATH=/opt/searxng/src:/opt/searxng/lib python3 -m searx.version freeze \
    && rm -rf /opt/searxng/src/.git /tmp/pip \
    && find /opt/searxng -name __pycache__ -prune -exec rm -rf {} +

# ============================================================================
# assistant-hub (Rust). cargo-chef builds the dependencies in their own layer,
# so a code change rebuilds only the workspace crates.
# ============================================================================
FROM lukemathwalker/cargo-chef:${CARGO_CHEF_VERSION}-rust-${RUST_VERSION}-slim-${DEBIAN_VERSION} AS chef
WORKDIR /src

FROM chef AS planner
COPY Cargo.toml Cargo.lock ./
COPY src src
COPY crates crates
RUN cargo chef prepare --recipe-path recipe.json

# ============================================================================
# Hush (optional STT cleanup, STT_DENOISE=hush): libweya_nc.so from the pinned
# Hush commit, the upstream C wrapper around DeepFilterNet's df crate with
# tract (pure Rust, no ONNX Runtime). The 16 kHz model bundle comes from a
# pinned Hugging Face revision and must match its SHA-256. Both go outside
# /models, so a mounted model folder does not hide them.
# ============================================================================
FROM chef AS hush-builder
ARG HUSH_COMMIT=9f6414e91461a8f4bdf9840c0cdcdcb7da986339
ARG HUSH_MODEL_REVISION=a55d932cbf6344d284ac985f21e7f6e5bc4d38a5
ARG HUSH_MODEL_SHA256=45632ccaa82b71bb743d6caa7c78e983fe2f2790a3af7f6ec48e6ed7ba085df6
RUN apt-get update && DEBIAN_FRONTEND=noninteractive apt-get install -y --no-install-recommends git ca-certificates curl \
    && rm -rf /var/lib/apt/lists/*
WORKDIR /hush
# Only native/ is checked out: the repository also holds checkpoints and binaries.
RUN git init -q . \
    && git remote add origin https://github.com/pulp-vision/Hush \
    && git fetch -q --depth 1 --filter=blob:none origin "${HUSH_COMMIT}" \
    && git checkout -q FETCH_HEAD -- native
RUN cd native/weya_nc_build/weya_nc \
    && cargo build --release --locked \
    && install -m644 target/release/libweya_nc.so /libweya_nc.so
RUN curl -fsSL --retry 3 -o /hush-dfnet16k-onnx.tar.gz \
        "https://huggingface.co/weya-ai/hush/resolve/${HUSH_MODEL_REVISION}/onnx/advanced_dfnet16k_model_best_onnx.tar.gz" \
    && echo "${HUSH_MODEL_SHA256}  /hush-dfnet16k-onnx.tar.gz" | sha256sum -c -

FROM chef AS rust-builder
# PyO3 links against libpython3.13 of the runtime base. bindgen (crates/media/build.rs)
# needs libclang and the llama.cpp headers of the image.
RUN apt-get update && DEBIAN_FRONTEND=noninteractive apt-get install -y --no-install-recommends python3-dev libclang-dev \
    && rm -rf /var/lib/apt/lists/*
ENV PYO3_PYTHON=/usr/bin/python3.13
COPY --from=llamacpp-stage /llama-include /llama-include
ENV LLAMA_INCLUDE_DIR=/llama-include
COPY --from=planner /src/recipe.json recipe.json
RUN cargo chef cook --release --locked --recipe-path recipe.json
COPY Cargo.toml Cargo.lock ./
COPY src src
COPY crates crates
RUN cargo build --release --locked -p assistant-hub && install -m755 target/release/assistant-hub /assistant-hub

# ============================================================================
# Runtime: Debian trixie slim. libpython3.13 is the only Python part: the hub
# embeds it for SearXNG. tini reaps zombies and forwards signals.
# ============================================================================
FROM debian:${DEBIAN_VERSION}-slim
ARG STT_MODEL_FILENAME=parakeet-ctc-0.6b-q8_0.gguf
ARG TTS_MODEL_FILENAME=pocket-tts-english-q8_0.gguf
ARG TTS_LANGUAGE=english
ARG TTS_MODEL_ID=pocket-tts
ARG TTS_VOICE_ID=alba
ARG STT_MODEL_NAME=parakeet-ctc-0.6b
ARG LLM_MODEL_FILENAME=
ARG LLM_FAMILY=
RUN apt-get update && DEBIAN_FRONTEND=noninteractive apt-get install -y --no-install-recommends \
        ca-certificates tini mesa-vulkan-drivers libvulkan1 libgomp1 libpython3.13 libssl3t64 libcurl4t64 \
    && rm -rf /var/lib/apt/lists/*

COPY --from=audiocpp-builder /audio.cpp/build/linux-vulkan-release/bin/audiocpp_server /usr/local/bin/audiocpp_server
COPY --from=parakeet-stage /libparakeet.so /usr/lib/libparakeet.so
COPY --from=hush-builder /libweya_nc.so /usr/lib/libweya_nc.so
COPY --from=hush-builder /hush-dfnet16k-onnx.tar.gz /opt/hush/hush-dfnet16k-onnx.tar.gz
COPY --from=llamacpp-stage /llama.cpp /opt/llama.cpp
COPY --from=ikllama-builder /ik_llama.cpp/build/bin/llama-server /opt/ik_llama.cpp/llama-server
# Fail the build here, not at runtime, if a shared library is missing.
RUN ! ldd /opt/llama.cpp/llama-server /opt/ik_llama.cpp/llama-server /opt/llama.cpp/*.so /usr/local/bin/audiocpp_server /usr/lib/libparakeet.so /usr/lib/libweya_nc.so \
        | grep 'not found'
COPY --from=models-stage /models /models
COPY --from=searxng-stage /opt/searxng /opt/searxng
COPY --from=rust-builder /assistant-hub /usr/local/bin/assistant-hub
# The model spec of the same audio.cpp commit as the binary.
COPY --from=audiocpp-builder /audio.cpp/model_specs/pocket_tts.json /app/model_specs/pocket_tts.json

ENV STT_MODEL_FILENAME=${STT_MODEL_FILENAME} \
    TTS_MODEL_FILENAME=${TTS_MODEL_FILENAME} \
    TTS_LANGUAGE=${TTS_LANGUAGE} \
    TTS_MODEL_ID=${TTS_MODEL_ID} \
    TTS_VOICE_ID=${TTS_VOICE_ID} \
    STT_MODEL_NAME=${STT_MODEL_NAME} \
    LLM_MODEL_FILENAME=${LLM_MODEL_FILENAME} \
    LLM_FAMILY=${LLM_FAMILY}

# audiocpp_server finds model_specs/ relative to the working directory.
WORKDIR /app
# Everything on one port: Wyoming (STT, TTS) and HTTP (/llm, /mcp, /web, /youtube).
EXPOSE 10300
HEALTHCHECK --interval=30s --timeout=10s --start-period=60s CMD ["assistant-hub", "healthcheck"]
ENTRYPOINT ["tini", "--", "assistant-hub"]
CMD ["serve"]
