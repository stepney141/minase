#!/usr/bin/env bash
: <<'USAGE'
複数の条件を順に実行する。必要な入力ファイルと出力先は環境変数で指定する。
compute bash measure.sh <出力タグ> <エンジン> <CPU番号をカンマで区切った列> S V N A B C D C2 L M M0 M16 T NS MS TAIL TAILH P

MSDG_OUT_DIR、MSDG_REFEREE、MSDG_EVAL、MSDG_REPLAY、MSDG_COOK_GOAL は必須。
MSDG_REPLAY は返された手順の再生の方法（input または diagram）で、measure.py の --replay へ渡す。
MSDG_COOK_GOAL は余詰の検査まで行う条件の探索目標（shortest_and_cooks または examine）で、--cook-goal へ渡す。
MSDG_MATE_CHECK は王手の条件（all_royals または any_royal、省略時は all_royals）で、--mate-check へ渡す。
S/V/MS/diag は MSDG_MATENRO、N/NS は MSDG_LONG、TAIL/TAILH は MSDG_TAIL、A は MSDG_POSITIONS、
C/C2 は MSDG_CORPUS、B/D/L/M/M0/M16/T/ME2 は MSDG_PROBLEMS、P は MSDG_PERIODIC を読む。
S/V/MS/diag は最初のCPUを使う。部分集合は measure.py を直接呼び出して指定する。
USAGE
set -euo pipefail
if (( $# < 4 )); then
    printf 'usage: %s TAG ENGINE CORES CONDITION...\n' "$0" >&2
    exit 2
fi
: "${MSDG_OUT_DIR:?}" "${MSDG_REFEREE:?}" "${MSDG_EVAL:?}" "${MSDG_REPLAY:?}" "${MSDG_COOK_GOAL:?}"
tag=$1 engine=$2 cores=$3
shift 3
script=$(dirname -- "${BASH_SOURCE[0]}")/measure.py
for condition in "$@"; do
    use_cores=$cores
    case $condition in
        S|V|MS|diag) input=${MSDG_MATENRO:?}; use_cores=${cores%%,*} ;;
        N|NS) input=${MSDG_LONG:?} ;;
        TAIL|TAILH) input=${MSDG_TAIL:?} ;;
        A) input=${MSDG_POSITIONS:?} ;;
        C|C2) input=${MSDG_CORPUS:?} ;;
        B|D|L|M|M0|M16|T|ME2) input=${MSDG_PROBLEMS:?} ;;
        K2) input=${MSDG_TWO_ROYALS:?} ;;
        P) input=${MSDG_PERIODIC:?}; use_cores=${cores%%,*} ;;
        *) printf 'unknown condition: %s\n' "$condition" >&2; exit 2 ;;
    esac
    taskset -c "$use_cores" python3 -B "$script" "$condition" --cores "$use_cores" --input "$input" \
        --engine "$engine" --referee-engine "$MSDG_REFEREE" --eval-file "$MSDG_EVAL" \
        --replay "$MSDG_REPLAY" --cook-goal "$MSDG_COOK_GOAL" --mate-check "${MSDG_MATE_CHECK:-all_royals}" \
        --out "$MSDG_OUT_DIR/$tag"
done
