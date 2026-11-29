#!/usr/bin/env bash
# フェーズ2の候補の速度の選別: 複数の版を、バッチの上限ごとに順に時計の測定で比べる。
# 使い方: bash run.sh <出力ディレクトリ> <名前>=<minase> [<名前>=<minase> ...]
# リポジトリの最上位で実行する。ONNX Runtimeの環境とXDG_CACHE_HOMEを設定してから呼ぶ。
# 探索のプロセスはコア10〜15に固定する（同じ機械のCPUの速度測定と重ねないため）。
set -euo pipefail
OUT=$1
shift
PROFILE=$(cd -- "$(dirname -- "${BASH_SOURCE[0]}")/../mcts-search-gpu-speedup-profile" && pwd)
NET=/mnt/synology_nas/minase/alphazero/nets/cycles-rl2-az/cycle-0100.onnx
RECORD=data/matches/mcts-royal-capture-temperature-royal-stc
COMMON=(--net "$NET" --cp-per-logit 1072.6529541015625 --rules L0,P0,R1,E0 --record "$RECORD"
  --pair 1 --pair 2 --pair 3 --pair 4 --pair 5 --pair 6 --mode clock)
mkdir -p "$OUT"
for batch in ${BATCHES:-16 64 256}; do
  for variant in "$@"; do
    name=${variant%%=*}
    bin=${variant#*=}
    taskset -c 10-15 python3 "$PROFILE/profile_replay.py" --minase "$bin" "${COMMON[@]}" --batch-size "$batch" \
      --out "$OUT/clock-stc-$name-b$batch.jsonl" 2> "$OUT/clock-stc-$name-b$batch.stderr"
  done
done
for file in "$OUT"/clock-stc-*.jsonl; do
  python3 "$PROFILE/summarize.py" "$file"
done > "$OUT/summary.jsonl"
