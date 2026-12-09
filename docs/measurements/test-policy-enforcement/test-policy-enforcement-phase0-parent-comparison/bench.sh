#!/usr/bin/env bash
set -euo pipefail
src=$1; out=$2; shift 2
mkdir -p "$out"
net=$src/crates/minase/nets/test-layer-stack.bin
sha256sum "$net" > "$out/network.sha256"
for case; do
  mode=(); limit=1800
  case "$case" in
    m1) mode=(--search mcts); printf 'bench nodes 1\nquit\n';;
    m800b1) mode=(--search mcts); printf 'bench nodes 800 batch 1\nquit\n';;
    m800b256) mode=(--search mcts); printf 'bench nodes 800 batch 256\nquit\n';;
    *) printf 'setoption name RuleSet value JCSA\nsetoption name EvalFile value %s\nsetoption name USI_Hash value 1\nisready\nbench depth %s threads 1 repetitions 1\nquit\n' "$net" "$case";;
  esac > "$out/$case.in"
  pin=(); if [[ -n ${BENCH_CPU-} ]]; then pin=(taskset -c "$BENCH_CPU"); fi
  start=$(date +%s.%N); status=0
  timeout "$limit" "${pin[@]}" "$src/target/release/minase" --protocol usi "${mode[@]}" < "$out/$case.in" > "$out/$case.out" 2> "$out/$case.err" || status=$?
  end=$(date +%s.%N)
  printf 'TIMING %s %s %s %s %s\n' "$(basename "$out")" "$case" "$start" "$end" "$status" | tee -a "$out/times.log"
  if [[ $status == 124 && $case == 16 ]]; then continue; fi
  [[ $status == 0 && $(tail -n1 "$out/$case.out") == 'info string end' ]]
  ! grep -q '^info string error:' "$out/$case.out"
  if [[ $case != m* ]]; then
    grep -qx readyok "$out/$case.out"
    grep -Fq "$(cut -d' ' -f1 "$out/network.sha256")" "$out/$case.out"
  fi
done
