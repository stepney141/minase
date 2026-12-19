#!/usr/bin/bash
set -euo pipefail
old=$(realpath "$1")
modern=$(realpath "$2")
folder=$(realpath "$3")
name=$4
mode=$5
cap=134217728
case "$name" in
    d24) key=stc ;;
    d25) key=ltc ;;
    d26) key=jcsa-stc ;;
    d30) key=jcsa-ltc ;;
    *) exit 1 ;;
esac
test "$(basename "$folder")" = "direct-screlu-combined-vs-v350-$key"
case "$mode:$key" in
    original:ltc) exe="$old"/target/release/checking ;;
    patched:jcsa-*) exe="$modern"/target/release/jcsa ;;
    patched:*) exe="$modern"/target/release/checking ;;
    *) exit 1 ;;
esac
out="$modern/$name/$mode-$cap"
test ! -e "$out.jsonl"
jq -r 'select(.unknown != {}) | "\(.run)=\(.pair)-\(.pair)"' "$folder/round-33554432.jsonl" | sort -u >"$out.txt"
cmp "$out.txt" "$folder/round-$cap.txt"
mapfile -t names <"$out.txt"
(( ${#names[@]} > 0 ))
"$exe" "$cap" "${names[@]}" >"$out.jsonl"
test "$(wc -l <"$out.jsonl")" = "$((2 * ${#names[@]}))"
if [[ $mode == original ]]; then
    jq -cS 'del(.open)' "$out.jsonl" >"$out.canonical"
    jq -cS . "$folder/round-$cap.jsonl" | cmp - "$out.canonical"
fi
jq -sc '[.[]|[.pair,.game,.open,.visits,(.found|length)]]' "$out.jsonl"
sha256sum "$out.jsonl"
