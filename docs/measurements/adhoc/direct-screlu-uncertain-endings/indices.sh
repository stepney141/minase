#!/usr/bin/bash
set -euo pipefail
dest=$(realpath "$1")
earlier=$(realpath "$2")
tag=$3
test ! -e "$dest/$tag.jsonl"
mapfile -t specs <"$earlier/uncertain.txt"
"$dest/target/release/checking" 1048576 "${specs[@]}" >"$dest/$tag.jsonl"
jq -cS 'del(.open)' "$dest/$tag.jsonl" | cmp - <(jq -cS . "$earlier/deep.jsonl")
jq -sce 'all(.[];(.open|group_by(.[1])|map({key:.[0][1],value:length})|from_entries)==.unknown)' "$dest/$tag.jsonl"
jq -sc '[.[]|.open[]]|length' "$dest/$tag.jsonl"
sha256sum "$dest/$tag.jsonl"
