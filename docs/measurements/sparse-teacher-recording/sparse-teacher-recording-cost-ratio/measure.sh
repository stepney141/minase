#!/usr/bin/env bash
# 記録する局面の間引きの設計書のフェーズ2の生成を、作業機で順に行う。
# 使い方: measure.sh <出力先の親ディレクトリ>
# 手順1は反復のコミットと生成用のコミット（2つの引数を省略）で500局ずつ、
# 手順2は生成用のコミットのいまの方式で7,500局、手順3は同じ引数に --record-one-in 4 --cheap-nodes 4000 を加えて7,500局を生成する。
# 生成器はヘッダの生成コミットを作業ディレクトリのgitから読むので、各生成器はそのworktreeで起動する。
# CPU時間は /usr/bin/time -v の出力（<名前>.time）から読む。
set -euo pipefail
out=$1
R=/home/stepney141/board-games/minase
ITERATION=$R/data/worktrees/sparse-teacher-recording-iteration
GENERATION=$R/data/worktrees/sparse-teacher-recording-generation
NET=/mnt/synology_nas/minase/nnue/nets/736227caec4d391a73595b47be877dccb06a570baae18e0ca0030b2c0dba0129.bin
COMMON=(--eval-file "$NET" --seed 9300000000 --nodes 20000 --random-moves 0 --concurrency 18
  --max-ply 4000 --hash-mb 16 --chunk-games 250)
mkdir -p "$out"

run() {
  local name=$1 worktree=$2
  shift 2
  if [[ -f $out/$name/teacher.mnsd ]]; then
    echo "skip $name"
    return
  fi
  echo "start $name $(date -u +%FT%TZ)"
  (cd "$worktree" && /usr/bin/time -v -o "$out/$name.time" ./target/release/minase data selfplay generate \
    "${COMMON[@]}" --output-dir "$out/$name" "$@" > "$out/$name.log" 2>&1)
  echo "done $name $(date -u +%FT%TZ)"
}

run repro-iteration "$ITERATION" --games 500
run repro-generation "$GENERATION" --games 500
run current "$GENERATION" --games 7500
run sparse "$GENERATION" --games 7500 --record-one-in 4 --cheap-nodes 4000
echo "all done $(date -u +%FT%TZ)"
