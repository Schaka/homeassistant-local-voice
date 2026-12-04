#!/usr/bin/env bash
# Builds llama-server of ik_llama.cpp at a pinned commit as one binary for any
# CPU with AVX2 and FMA. The Dockerfile and CI both call it, so they build the
# same program.
#
#   scripts/build-ik-llama.sh COMMIT FOLDER     # result: FOLDER/build/bin/llama-server
#
# After the checkout, the script applies each file of patches/ik_llama.cpp in
# name order. A patch adds what upstream does not have yet, for example a model
# architecture. A patch that does not apply stops the build.
#
# -march=native bakes the instruction set of the build machine into the binary.
# A binary built on a CPU with AVX-512 dies with SIGILL on a CPU without it.
# So the build names the instruction sets: AVX2, FMA, F16C and BMI2. ik_llama.cpp
# chooses its fastest code at compile time, so a build for more instruction sets
# is a separate build.
set -euo pipefail
commit=${1:?commit of ik_llama.cpp}
dir=${2:?folder for the source and the build}
mkdir -p "$dir"
if [ ! -d "$dir/.git" ]; then
    git -C "$dir" init -q
    git -C "$dir" remote add origin https://github.com/ikawrakow/ik_llama.cpp
fi
git -C "$dir" fetch -q --depth 1 origin "$commit"
# A folder from an earlier run holds the patched sources. The reset and the
# clean give the patches a clean tree, and the build folder stays for a fast
# rebuild.
git -C "$dir" reset -q --hard FETCH_HEAD
git -C "$dir" clean -q -fdx -e /build
patches="$(cd "$(dirname "$0")/.." && pwd)/patches/ik_llama.cpp"
for patch in "$patches"/*.patch; do
    [ -e "$patch" ] || continue
    git -C "$dir" apply "$patch"
done
cmake -S "$dir" -B "$dir/build" -DCMAKE_BUILD_TYPE=Release \
    -DGGML_NATIVE=OFF -DGGML_AVX2=ON -DGGML_FMA=ON -DGGML_F16C=ON -DGGML_BMI2=ON -DGGML_AVX512=OFF \
    -DLLAMA_CURL=OFF -DBUILD_SHARED_LIBS=OFF
cmake --build "$dir/build" --config Release -j "$(nproc)" --target llama-server
test -x "$dir/build/bin/llama-server"
