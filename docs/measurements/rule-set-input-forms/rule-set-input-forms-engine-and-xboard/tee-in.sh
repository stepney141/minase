#!/bin/sh
# 使い方: tee-in.sh <記録先ディレクトリ> <エンジン> [引数...]
# エンジンの標準入力へ届いた行を、起動ごとに別のファイルへ写す。
dir="$1"; shift
mkdir -p "$dir"
tee "$dir/$(date +%s%N)-$$.in" | "$@"
