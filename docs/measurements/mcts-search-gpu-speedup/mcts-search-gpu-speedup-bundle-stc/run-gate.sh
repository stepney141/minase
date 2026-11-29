#!/usr/bin/env bash
# PV-MCTSどうしのコミット対コミットの対局を、同じネットと勝率尺度で起動する。
# 使い方: bash run-gate.sh <ハーネスのminase> <候補のコミット> <基準のコミット> <測定名> <シード> <規則> <思考制限> <判定の引数...>
# 例:     bash run-gate.sh target/release/minase <候補> <基準> mcts-search-gpu-speedup-bundle-stc 20261129200000 \
#             lishogi time=10000+100 gsprt --max-pairs 3000
# リポジトリの最上位で実行する。ONNX Runtimeの環境（tools/train/zero/env.sh）とXDG_CACHE_HOMEを設定してから呼ぶ。
set -euo pipefail
HARNESS=$1
CANDIDATE=$2
BASELINE=$3
NAME=$4
SEED=$5
RULES=$6
LIMIT=$7
shift 7
NET=/mnt/synology_nas/minase/alphazero/nets/cycles-rl2-az/cycle-0100.onnx
SCALE=1072.6529541015625
exec "$HARNESS" match run --run-dir "data/matches/$NAME" --seed "$SEED" \
  --candidate "commit:$CANDIDATE" --baseline "commit:$BASELINE" \
  --candidate-args "--search mcts" --baseline-args "--search mcts" \
  --candidate-option "NnModel=$NET" --candidate-option "NnCpPerLogit=$SCALE" \
  --baseline-option "NnModel=$NET" --baseline-option "NnCpPerLogit=$SCALE" \
  --rules "$RULES" --each "$LIMIT" --concurrency 2 "$@"
