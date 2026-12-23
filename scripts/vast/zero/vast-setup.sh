#!/usr/bin/env bash
# vast.aiの機械に学習環境を導入し、minaseをビルドして機械の構成を表示する。
# 使い方: bash vast-setup.sh /workspace/minase-<40桁のコミット>.tar /workspace/<ONNX Runtimeの書庫>
# ONNX Runtimeの書庫はGitHubのリリースから取得できなくなったので、作業機から送ってenv.shのORT_SHA256と照合し、
# setup.shが取得を省くように.runtime/へ展開しておく。
set -euo pipefail
date -Is
if [[ $# -ne 2 || ! -f "$1" || ! -f "$2" ]]; then
    printf 'ソースの書庫とONNX Runtimeの書庫を指定してください\n' >&2
    exit 1
fi

apt-get update
date -Is
apt-get install -y --no-install-recommends \
    ca-certificates curl rsync python3 build-essential pkg-config git xz-utils procps time
date -Is

mkdir -p /workspace/src /workspace/az /workspace/cache
tar -xf "$1" -C /workspace/src
(
    source /workspace/src/tools/train/zero/env.sh
    [[ "$(basename -- "$2")" == "onnxruntime-linux-x64-gpu_cuda13-$ORT_VERSION.tgz" ]]
    printf '%s  %s\n' "$ORT_SHA256" "$2" | sha256sum -c -
    mkdir -p /workspace/src/tools/train/zero/.runtime
    tar -xzf "$2" -C /workspace/src/tools/train/zero/.runtime
    test -d "$ORT_DIR"
)
date -Is
bash /workspace/src/tools/train/zero/setup.sh
source /workspace/src/tools/train/zero/env.sh
bash /workspace/src/tools/train/zero/sync-env.sh
date -Is
(cd /workspace/src && cargo +"$RUST_TOOLCHAIN" build --release --bin minase)
date -Is

nvidia-smi --query-gpu=name,memory.total,driver_version,compute_cap --format=csv
nproc
if [[ -f /sys/fs/cgroup/cpu.max ]]; then
    cat /sys/fs/cgroup/cpu.max
else
    cat /sys/fs/cgroup/cpu/cpu.cfs_quota_us
    cat /sys/fs/cgroup/cpu/cpu.cfs_period_us
fi
LC_ALL=C lscpu | grep -E 'Model name|Thread|Core|Socket'
free -g
df -h /workspace
date -Is
echo setup-done
