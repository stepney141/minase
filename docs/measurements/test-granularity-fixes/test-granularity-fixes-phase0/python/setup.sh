#!/usr/bin/env bash
set -euo pipefail

here=$(cd -- "$(dirname -- "${BASH_SOURCE[0]}")" && pwd)
root=$(cd -- "$here/../../../.." && pwd)
master=$(git -C "$root" worktree list --porcelain | awk '/^worktree / && !seen {sub(/^worktree /, ""); print; seen=1}')
cd -- "$root/tools/train/zero"
if [[ -e .runtime || -e .venv ]]; then
    echo 'This procedure requires a worktree with no zero runtime or venv' >&2
    exit 1
fi
mkdir -p "$here/logs"
export CUDA_VISIBLE_DEVICES= CARGO_BUILD_JOBS=2 PYTHONDONTWRITEBYTECODE=1
# Only the toolchain binaries, interpreter and ONNX Runtime remain hardlinked.
# Cargo updates its registry and cache in place; uv can take the Python lock.
cp -al -- "$master/tools/train/zero/.runtime" .runtime
mkdir -- .runtime/cargo.private
cp -a --reflink=auto -- .runtime/cargo/. .runtime/cargo.private/
mv -- .runtime/cargo .runtime/cargo.linked
mv -- .runtime/cargo.private .runtime/cargo
rm -r -- .runtime/cargo.linked
if [[ -f .runtime/python/.lock ]]; then
    cp -a -- .runtime/python/.lock .runtime/python/.lock.private
    mv -f -- .runtime/python/.lock.private .runtime/python/.lock
fi
source ./env.sh
mkdir -p -- .runtime/bin
if [[ ! -x .runtime/bin/uv ]]; then
    nice -n 10 curl -LsSf "https://astral.sh/uv/$UV_VERSION/install.sh" |
        nice -n 10 env UV_UNMANAGED_INSTALL="$ZERO_DIR/.runtime/bin" sh
fi
nice -n 10 uv --version
nice -n 10 cargo --version
nice -n 10 uv sync --frozen
nice -n 10 .venv/bin/python -c 'import minase_mnsd_reader, torch; print(minase_mnsd_reader.__file__, torch.__version__, torch.cuda.is_available())'
