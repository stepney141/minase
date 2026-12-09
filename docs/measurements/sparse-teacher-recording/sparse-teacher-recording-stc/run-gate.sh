#!/usr/bin/env bash
# 記録する局面の間引きの候補のネットを、基準のネット（第3世代）と段階ゲートで比べる。
# 使い方: run-gate.sh <stc|ltc> <候補のネット> <同時対局数> [追加の引数...]
# 候補と対照の両方に反復のコミットのエンジンを使い、ネットだけをEvalFileで替える。
# 測定名は sparse-teacher-recording-<stc|ltc>、シードはSTCが 20,261,340,000,000、LTCが 20,261,340,500,000 である。
# LTCの延長は、同じ引数に --resume と --target-pairs を加えて起動し直す。
set -euo pipefail
stage=$1
candidate=$2
concurrency=$3
shift 3
R=/home/stepney141/board-games/minase
D=$R/data/sparse-teacher-recording
commit=f2eb705febe317229addc561ff8a0838c545e2eb
baseline=/mnt/synology_nas/minase/nnue/nets/cbbccf6f5ee7097fd890086d2cf4bca72ed969da28353cb0c4a2f4d781acc244.bin
binary=$R/data/worktrees/sparse-teacher-recording-iteration/target/release/minase
name=sparse-teacher-recording-$stage
case $stage in
  stc) seed=20261340000000; limits=(--each time=10000+100); gsprt=(gsprt --max-pairs 3000) ;;
  ltc) seed=20261340500000; limits=(--each time=60000+200); gsprt=(gsprt) ;;
  *) echo "stc か ltc を指定してください" >&2; exit 2 ;;
esac
cd "$R"
exec systemd-run --user --unit="$name" --same-dir --collect -p Nice=19 -p MemoryMax=12G -p MemorySwapMax=0 \
  --setenv=PATH="$PATH" \
  -p StandardOutput=append:"$D/$name.log" -p StandardError=append:"$D/$name.log" \
  "$binary" match run \
  --run-dir "data/matches/$name" --seed "$seed" \
  --candidate "commit:$commit" --baseline "commit:$commit" \
  --candidate-option "EvalFile=$candidate" --baseline-option "EvalFile=$baseline" \
  --rules lishogi "${limits[@]}" --concurrency "$concurrency" "$@" "${gsprt[@]}"
