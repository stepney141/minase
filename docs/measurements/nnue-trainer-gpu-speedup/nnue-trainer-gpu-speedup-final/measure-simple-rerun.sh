#!/usr/bin/env bash
# フェーズ5の作業機の測定のうち、別の測定とGPUを共用したSimpleの学習を測り直す。
#   measure-final.sh <出力ディレクトリ>
set -uo pipefail
ROOT=/home/stepney141/board-games/minase
OUT=$1; mkdir -p "$OUT"
B=$ROOT/data/nnue-trainer-gpu-speedup/bin
BASE=$B/minase-trainer-767e729f P1=$B/minase-trainer-70908127 NEW=$B/minase-trainer-940e97e5
CK=$ROOT/data/nnue-trainer-gpu-speedup/checkpoints
T=$ROOT/data/nnue-generation-iteration/gen-1/teacher
ALL=$(for i in $(seq 0 42); do printf '%s/book-%d.mnsd ' "$T" "$i"; done)
FOUR="$T/book-0.mnsd $T/book-1.mnsd $T/book-2.mnsd $T/book-3.mnsd"
KT=733.1159421542734
BOT=minase-lishogi-bot-bot-1
if pgrep -af '[m]inase (match run|spsa)|[c]argo (build|test|clippy)|[r]ustc |[m]inase-trainer nnue'; then echo 'other load running; aborting' >&2; exit 1; fi
while pgrep -f '^/opt/minase/minase --protocol usi' >/dev/null; do sleep 30; done
docker stop "$BOT" >/dev/null; echo "bot stopped at $(date -Is)"
body() {
  set -e
  common="--data $ALL --rules lishogi --teacher-cp-per-logit $KT --lambda 1.0 --batch 16384 --superbatches 1 --batches-per-superbatch 2000 --lr-schedule cosine:1:0.027 --validation-superbatches 1 --seed 1 --device cuda"
  tr() { local bin=$1 tag=$2 s=$3 t=$4 r=$5
    $bin nnue train $s $common --threads $t --output-dir $OUT/train-$s-$tag-t$t-r$r > $OUT/train-$s-$tag-t$t-r$r.log 2>&1; }
  tr $BASE base simple 16 2; tr $NEW new simple 16 2
  tr $NEW new simple 16 3; tr $BASE base simple 16 3
}
status=0
(body) || status=$?
docker start "$BOT" >/dev/null
echo "bot started at $(date -Is); finished with status $status"
exit "$status"
