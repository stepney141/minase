# 詰み手順の表示を修正した版での通常探索と詰み探索の照合

## 目的

公開版v3.5.0との対局には、[序中盤の駒の点数を補正した評価関数](../direct-screlu-evaluation/direct-screlu-evaluation-corrected-ltc.md)を使い、[探索係数83項目を替えた版](../direct-screlu-search-coefficients/direct-screlu-search-coefficients-ltc.md)を用いた。
この対局版に、[詰み探索が応手を選んで表示する処理の修正](../../plans/archived/mate-search-any-upper-bound-line.md)を取り込んだものを統合版と呼ぶ。
統合版の通常探索が対局版と同じ結果を返すか、詰み探索が[表示を修正した版](direct-screlu-mate-lines.md)と同じ結果を返すかを調べた。

## コマンドライン

公開版と対局したときの棋譜を`data/matches`に、対局時の実行ファイルを`target/match-cache`に置き、リポジトリ本体のルートから実行する。
シェル変数`mate`と`lines`には、それぞれ[詰みを調べたとき](direct-screlu-checking-wins.md)と[表示手順を調べ直したとき](direct-screlu-mate-lines.md)の作業ディレクトリを指定する。
`mate`からは規則セット`JCSA`用の処理を、`lines`からは手順の表示を修正した版の出力と再探索の対象一覧を読み込む。
`compute`は測定に使った作業機でメモリ使用量を制限するコマンドである。

```bash
set -euo pipefail
base=$PWD/data/worktrees/direct-screlu-search-coefficients/docs/measurements/adhoc
src=$base/direct-screlu-mate-lines
d=$(mktemp -d)
mkdir "$d/engine"
git archive a859cc8b21a3c1d861000e50b049667e4a296e53 | tar -xf - -C "$d/engine"
(
    cd "$d/engine"
    compute env CARGO_BUILD_JOBS=2 cargo build --release --offline --locked -p minase --bin minase
)
current="$d/engine/target/release/minase"
original=target/match-cache/9275575114332847564f57fbd2fe643dfe6b61b5/minase
net=data/direct-screlu-evaluation/d7a1edb63e8acab062eb24cc52fb137a610ffc8a94243c7a75f42c89e13f5451.bin
sha256sum "$current" "$original" "$net"
compute python3 -I "$base/direct-screlu-mate-integration/search.py" "$base" "$mate/jcsa" \
    "$original" "$current" "$net" >"$d/equal.jsonl"
test "$(wc -l <"$d/equal.jsonl")" = 382
jq -sc '[.[].depth[0]]|add' "$d/equal.jsonl"
jq -sc 'group_by(.rules,.limit,.source) | map([.[0].rules,.[0].limit,.[0].source,length])' "$d/equal.jsonl"
compute python3 -I "$src/lines.py" "$base" "$mate/jcsa" "$src/all.tsv" \
    "$current" "$net" 64 8388608 >"$d/all.jsonl"
cmp "$lines/fixed.jsonl" "$d/all.jsonl"
compute python3 -I "$src/lines.py" "$base" "$mate/jcsa" "$lines/remaining.tsv" \
    "$current" "$net" 256 33554432 >"$d/remaining.jsonl"
cmp "$lines/fixed-more.jsonl" "$d/remaining.jsonl"
sha256sum "$d"/{equal,all,remaining}.jsonl
```

[通常探索の照合](direct-screlu-mate-integration/search.py)では、公開版と対局した3条件から各8ペアを番号順に取った。
対局サイトの規則に合わせた[`lishogi`の短時間](direct-screlu-combined-vs-v350-stc.md)、[`lishogi`の長時間](direct-screlu-combined-vs-v350-ltc.md)、日本中将棋連盟の規則に基づく[`JCSA`の短時間](direct-screlu-combined-vs-v350-jcsa-stc.md)である。
各局で開始手順を終えた直後、そこから終局までの手数の半分（端数切り捨て）を進めた時点、終局の5手前の3か所を調べた。
合わせて3条件 × 8ペア × 2局 × 3か所の延べ144手番となる。
ここに[過去に詰みを確認した47手番](direct-screlu-mate-lines/all.tsv)を加えた。
先後を入れ替えた2局は同じ開始手順で指すため、開始手順の直後の24手番はそれぞれ2回ずつ含まれる。
規則と初期局面からの手順がともに同じものをまとめると、167通りになる。

通常探索では、手番ごとに初期局面からの手順を再生し、探索局面数の上限を20,000と400,000に指定した。
盤面と手番、最後に返した指し手のほか、完了した各深さでの評価値、探索局面数、読み筋を比較した。
時間と1秒当たりに読んだ局面数は比較していない。

詰み探索には同じ47手番を使い、[判定と表示手順を照合する処理](direct-screlu-mate-lines/lines.py)で、詰みを1つ求める`any`と最短手数を求める`shortest`の2通りを探索の目標に指定した。

## エンジン

通常探索は対局版と統合版、詰み探索は修正版と統合版で比べた。
統合版の作業ブランチには、表示手順の修正を`master`に統合したコミット`02d0003b`を取り込んだ。

| 版 | コミット | 実行ファイルのSHA-256 |
| --- | --- | --- |
| 対局版 | `9275575114332847564f57fbd2fe643dfe6b61b5` | `ec9183f1bffe0bfc872e97caa071c3b171fd58c3be8916cdc26ea649f56e9c5d` |
| 修正版 | `f0558ed9b13d866057730c80538c1c81ecd65408` | `933e9d214353eb2f8fc06e11974455e691e986b019951840d6f6e2386a136a9f` |
| 統合版 | `a859cc8b21a3c1d861000e50b049667e4a296e53` | `23dc40b74de616d95e1c47303c76751d90ad76eeab1dbd4e5f26ca8da07b87d4` |

対局版と統合版は、どちらも対局時と同じ補正版の重みを指定して起動した。
重みファイルのSHA-256は`d7a1edb63e8acab062eb24cc52fb137a610ffc8a94243c7a75f42c89e13f5451`である。
修正版は第3世代の重みで起動したが、詰み探索では評価関数を使わない。

## 環境

2026年12月15日にIntel Core Ultra 7 265KFで測定した。
実際の測定では通常探索と詰み探索に1コアずつ割り当てて並行して実行した。上のコマンド例では順に実行する。
どちらも1スレッドとし、投了の閾値は設定できる最大の99,999にした。
[規則セット](../../rules/chu-shogi.md#第10章ローカルルール)は棋譜と同じ`lishogi`または`JCSA`を使った。
通常探索の置換表は256 MiBとした。
詰み探索では置換表を64 MiBとし、[探索と検証で局面を訪れる回数](../../guides/usi-extensions.md)を8,388,608回までとした。
初回の詰み探索で最短手数を確定できなかった1手番については、それぞれ256 MiB、33,554,432に増やして再び調べた。

## 結果

### 通常探索

延べ191手番に2通りの上限を指定した382件すべてで、対局版と統合版が同じ指し手を返した。
深さ1から1手ずつ深く読む反復深化法を使うため、深さを1つ読み終えるごとに反復が1回完了する。
各探索で最後に読み終えた深さを足すと各版で計5,773回になり、どの反復でも評価値、探索局面数、読み筋が一致した。

| 規則 | 探索局面数の上限 | 公開版との対局から抽出した手番数 | 詰みを確認済みの手番数 | 完了した反復数 |
| --- | ---: | ---: | ---: | ---: |
| `lishogi` | 20,000 | 96 | 44 | 1,501 |
| `lishogi` | 400,000 | 96 | 44 | 2,695 |
| `JCSA` | 20,000 | 48 | 3 | 594 |
| `JCSA` | 400,000 | 48 | 3 | 983 |

### 詰み探索

47手番すべてで、`any`と`shortest`の両方が詰みと判定した。
両方の目標で、修正版と統合版の訪問数、判定、表示した手順が一致した。
初回の探索で46手番の最短手数が確定し、残る1手番についても上限を引き上げたところ、両方の版で同じ27手の最短手順を復元できた。

### 照合に使った出力のSHA-256

`equal.jsonl`には通常探索の照合結果を、`all.jsonl`には初回の詰み探索の結果を、`remaining.jsonl`には最短手数を確定するために上限を増やしたときの結果を記録した。

```text
9b3f886aed3686d06442b5c5b80d0142a10886313ccf49961fdb6fc0e0cd502d  equal.jsonl
a47cf0a3d22de7b93c1cea1e39f5a2d01a26278b58060958b2595b082d37d479  all.jsonl
d767bcd361d3ad716433f4365f96636a48a0fc6b90ea224f3af727051bb06ba3  remaining.jsonl
```

## 結論

調べた範囲では、詰み手順の修正を取り込んでも通常探索の結果は変わらず、詰み探索でも修正版と判定、訪問数、表示手順が一致した。
探索局面数を固定した照合なので、時間制限の下で同じ深さまで読めるかどうか、また勝率が変わるかどうかは確かめていない。
そのため、公開版との対局成績は対局版のものとして扱う。
