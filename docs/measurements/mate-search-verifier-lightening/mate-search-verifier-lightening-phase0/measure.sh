#!/usr/bin/env bash
: <<'USAGE'
複数の条件を順に実行する。必要な入力ファイルと出力先は環境変数で指定する。
compute bash measure.sh <出力タグ> <エンジン> <CPU番号をカンマで区切った列> S V N A B C D C2 L M T NS MS

MSDG_OUT_DIR、MSDG_REFEREE、MSDG_EVAL は必須。
S/V/MS/diag は MSDG_MATENRO、N/NS は MSDG_LONG、A は MSDG_POSITIONS、
C/C2 は MSDG_CORPUS、B/D/L/M/T は MSDG_PROBLEMS を読む。
S/V/MS/diag は最初のCPUを使う。部分集合は measure.py を直接呼び出して指定する。
USAGE
set -euo pipefail
if (( $# < 4 )); then
    printf 'usage: %s TAG ENGINE CORES CONDITION...\n' "$0" >&2
    exit 2
fi
: "${MSDG_OUT_DIR:?}" "${MSDG_REFEREE:?}" "${MSDG_EVAL:?}"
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
        B|D|L|M|T) input=${MSDG_PROBLEMS:?} ;;
        *) printf 'unknown condition: %s\n' "$condition" >&2; exit 2 ;;
    esac
    taskset -c "$use_cores" python3 -B "$script" "$condition" --cores "$use_cores" --input "$input" \
        --engine "$engine" --referee-engine "$MSDG_REFEREE" --eval-file "$MSDG_EVAL" \
        --out "$MSDG_OUT_DIR/$tag"
done
