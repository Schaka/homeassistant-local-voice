# Patches for ik_llama.cpp

`scripts/build-ik-llama.sh` applies each `*.patch` file of this folder to `IKLLAMA_COMMIT`, in name order. The folder holds no patch, so the image builds upstream ik_llama.cpp as it is.

The Dockerfile copies this folder. This file keeps the folder in git.
