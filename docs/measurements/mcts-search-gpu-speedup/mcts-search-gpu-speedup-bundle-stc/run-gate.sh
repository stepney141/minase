#!/usr/bin/env bash
# PV-MCTSどうしのコミット対コミットの対局を、同じネットと勝率尺度、規則JCSAで起動する。
# ネットは1回目の強化学習のサイクル32（nets/cycle-0032.onnx、float32入出力の旧形式）を、convert_legacy_net.pyで
# 現行の形式（uint8入力、詰めたFP16方策）へ書き換えたものである。重みと計算は同じである。
# 2回目の強化学習のサイクル100と32のネットどうしでは、JCSAとlishogiの規則で対局が反復の引き分けに終わり、
# 反復を禁じるR2では4096手の打ち切りが多く、判定できなかった（2026年11月29日の利用者の決定でサイクル32にした）。
# 使い方: bash run-gate.sh <ハーネスのminase> <候補のコミット> <基準のコミット> <測定名> <シード> <思考制限> <NnBatchSize> <判定の引数...>
# 例:     bash run-gate.sh target/release/minase <候補> <基準> mcts-search-gpu-speedup-bundle-stc 20261129200000 \
#             time=10000+100 16 gsprt --max-pairs 3000
# 段階ゲートのNnBatchSizeは過去のMCTSどうしの測定と同じ16とする。既定の256では、このネットでもSTCの対局が反復の引き分けに偏った。
# スモークテストでは、時間切れの危険が大きい既定の256でも指させる。
# リポジトリの最上位で実行する。ONNX Runtimeの環境（tools/train/zero/env.sh）とXDG_CACHE_HOMEを設定してから呼ぶ。
set -euo pipefail
HARNESS=$1
CANDIDATE=$2
BASELINE=$3
NAME=$4
SEED=$5
LIMIT=$6
BATCH=$7
shift 7
NET=$(pwd)/data/nets/rl1-cycle-0032-u8f16.onnx
SCALE=1072.6529541015625
exec "$HARNESS" match run --run-dir "data/matches/$NAME" --seed "$SEED" \
  --candidate "commit:$CANDIDATE" --baseline "commit:$BASELINE" \
  --candidate-args "--search mcts" --baseline-args "--search mcts" \
  --candidate-option "NnModel=$NET" --candidate-option "NnCpPerLogit=$SCALE" --candidate-option "NnBatchSize=$BATCH" \
  --baseline-option "NnModel=$NET" --baseline-option "NnCpPerLogit=$SCALE" --baseline-option "NnBatchSize=$BATCH" \
  --rules JCSA --each "$LIMIT" --concurrency 2 "$@"
