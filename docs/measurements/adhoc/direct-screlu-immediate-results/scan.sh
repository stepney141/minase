#!/usr/bin/bash
set -euo pipefail
d=$(realpath "$1")
shift
for name in "$@"; do
    r=data/matches/$name
    case $(jq -er .rules_source "$r/manifest.json") in
        JCSA) binary=jcsa ;;
        lishogi) binary=lishogi ;;
        *) exit 1 ;;
    esac
    n=$(jq -er 'map(.target_pairs) | unique | if length==1 then .[0] else error("target changed") end' "$r/invocations.json")
    test "$(jq -er .mode.kind "$r/manifest.json")" = elo
    test "$n" = 100 || test "$n" = 200
    out="$d/$name.jsonl"
    test ! -e "$out"
    date -u
    "$d/target/release/$binary" "$name=1-$n" >"$out"
    test "$(wc -l <"$out")" = "$((2*n))"
    sha256sum "$out"
    date -u
done
