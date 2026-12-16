# 詰みを見逃した可能性のある47手番での詰み判定と手順の再検証

## 目的

minaseの公開版v3.5.0は、詰みを1つ求める設定（`any`）で、受け方がほとんど抵抗しない手順を表示する場合があった。
詰みを検証した結果と表示した手順の長さを区別するため、負けた側や引き分けた側に詰みがあった47手番を、表示の修正前後で調べ直した。
ここでいう詰みとは、攻め方が王手と相手に残る[王駒](../../rules/chu-shogi.md#第20条王駒)をすべて取る手だけで勝ちを強制できることを指す。
王将または玉将に加えて、醉象が成った太子も王駒に含まれる。

## コマンドライン

対象は、[過去の探索を引き継いで指し直した41手番](direct-screlu-history-on-checking-wins.md)、[日本中将棋連盟の規則で詰みを確認した2手番](direct-screlu-checking-wins.md)、公開版との短時間対局で詰みを確認した5手番である。
最後の5手番の内訳は[対局サイトの規則に合わせた `lishogi`](direct-screlu-combined-vs-v350-stc.md)で4手番、[日本中将棋連盟の規則に基づく `JCSA`](direct-screlu-combined-vs-v350-jcsa-stc.md)で1手番だった。
`lishogi`の第18ペア第2局の658手目が最初の41手番にも含まれるため、重複を除くと47手番となる。
[一覧](direct-screlu-mate-lines/all.tsv)は測定名、ペア番号、局番号、手数の順で、以下では手数をすべて開始手順を終えてから数える。

実行ファイルと棋譜を置いた主作業ツリーのルートで実行する。変数`gen3`は手元の重みの絶対パスに置き換える。
[以前に詰みを調べたとき](direct-screlu-checking-wins.md)の作業ディレクトリを `mate` とし、その中の `jcsa` ディレクトリを利用する。
`compute`は、測定した作業機のメモリ使用量を制限するコマンドである。

```bash
set -euo pipefail
base=$PWD/data/worktrees/direct-screlu-search-coefficients/docs/measurements/adhoc
src=$base/direct-screlu-mate-lines
d=$(mktemp -d)
mkdir "$d/engine"
git archive f0558ed9b13d866057730c80538c1c81ecd65408 | tar -xf - -C "$d/engine"
(
    cd "$d/engine"
    compute env CARGO_BUILD_JOBS=1 cargo build --release --offline --locked -p minase --bin minase
)
old=target/match-cache/e057548780ba86738fd1c25bcd67ab24b49b7430/minase
release=target/match-cache/6ba7768bb61be2efd4833bc8707cde1baa047abe/minase
fixed="$d/engine/target/release/minase"
corrected=data/direct-screlu-evaluation/d7a1edb63e8acab062eb24cc52fb137a610ffc8a94243c7a75f42c89e13f5451.bin
gen3=/mnt/synology_nas/minase/nnue/nets/415020879b9086772acb168397dfa406a1432350c151f87b635b3f271153d1a9.bin
sha256sum "$old" "$release" "$fixed"
probe() {
    compute python3 -I "$src/lines.py" "$base" "$mate/jcsa" "$src/all.tsv" "$1" "$2" 64 8388608
}
probe "$old" "$corrected" >"$d/old.jsonl"
probe "$release" "$gen3" >"$d/release.jsonl"
probe "$fixed" "$gen3" >"$d/fixed.jsonl"
compute python3 -I "$src/summary.py" "$d"/{old,release,fixed}.jsonl

jq -r 'select(.shortest.shortest | contains("status=upper_bound")) | .key | @tsv' \
    "$d/fixed.jsonl" >"$d/remaining.tsv"
test "$(wc -l <"$d/remaining.tsv")" = 1
again() {
    compute python3 -I "$src/lines.py" "$base" "$mate/jcsa" "$d/remaining.tsv" "$1" "$2" 256 33554432
}
again "$old" "$corrected" >"$d/old-more.jsonl"
again "$release" "$gen3" >"$d/release-more.jsonl"
again "$fixed" "$gen3" >"$d/fixed-more.jsonl"
compute python3 -I "$src/summary.py" "$d"/{old,release,fixed}-more.jsonl
```

[各手番の手前までの指し手を再生し](direct-screlu-mate-lines/lines.py)、実戦と同じ規則を指定した。
詰み探索の目標を `any` と `shortest` に設定し、`go mate infinite nodes 8388608` でそれぞれ探索した。
各探索で全応手に対する勝ち筋を検証できた場合（`verified=mate`）に限り、詰みと数えた。
`checkmate` 行の手順は最後まで盤上で再生し、攻め方の勝ちになることを確かめた。

`any` は詰みを1つ確認できれば探索を終える。
`shortest` はさらに、攻め方が最も早く勝とうとし、受け方が最も長く抵抗した場合の手数を求める。
`shortest`で`status=exact`と報告された手数だけを最短手数とした。
複数の版で手数が確定した場合は[値の一致を確認した](direct-screlu-mate-lines/summary.py)。

## エンジン

詰みの判定に対局用の評価関数は使わないが、起動時に旧版には序中盤の駒の点数を補正した重みを、公開版と修正版には第3世代の重みを指定した。
[訪問数](../../../crates/minase/src/search/mate/mod.rs)は、探索と検証で局面を訪れた回数で、置換表によって探索を省いた場合も数える。
初回は3つの版で置換表を64 MiB、訪問数の上限を8,388,608とし、経過時間には上限を設けなかった。
最短手数が確定しなかった1手番では、置換表を256 MiB、訪問数の上限を33,554,432に増やして3つの版で再度調べた。

| 版 | コミット | 実行ファイルのSHA-256 |
| --- | --- | --- |
| 旧版 | `e057548780ba86738fd1c25bcd67ab24b49b7430` | `7c96519496e3dcb0e87c269a28eed76d7557aac361a9f237085c9eae6373f24d` |
| 公開版v3.5.0 | `6ba7768bb61be2efd4833bc8707cde1baa047abe` | `d345ffc9c9225ed851eb06dca79b168ab448e85298900a06360a629ec21f80cf` |
| 手順の修正版 | `f0558ed9b13d866057730c80538c1c81ecd65408` | `933e9d214353eb2f8fc06e11974455e691e986b019951840d6f6e2386a136a9f` |

旧版での詰み探索の手数の上限は256手、公開版と修正版では8,192手だった。
公開版までの `any` は、受け方の応手をすべて検証しても、表示する手順では受け方の手番ごとに合法手生成器が最初に返した手を選んでいた。
修正版は、詰みの証明に使った手順のうち受け方が最も長く抵抗した手順を返す。
同じ手数だけ抵抗できる応手が複数あるときは、次の1手で王駒をすべて取られずに済むものを優先する。

## 環境

2026年12月15日に Intel Core Ultra 7 265KF（物理20コア、メモリ30.9 GiB）を使い、3つの版を順に実行した。
並行していた自己対局と重ならないように1コアを割り当て、1スレッドで探索した。
規則は棋譜に合わせ、[規則セット](../../rules/chu-shogi.md#第10章ローカルルール)の `lishogi` と `JCSA` を使った。

## 結果

### 詰みの判定と表示した手順

3つの版は `any` と `shortest` のどちらでも47手番すべてを詰みと判定し、表示した手順を最後まで再生するとすべて攻め方の勝ちになった。
公開版と修正版の `any` を比べると、47手番すべてで訪問数と初手は同じだったが、手順全体が一致したものはなかった。

初回は3つの版で同じ46手番の最短手数が確定し、5〜21手の範囲で一致した。
表の左の3列は、この46手番で`any`が表示した手順の長さを最短手数と比べた内訳である。
右端の列には最短手数が確定しなかった1手番も含めた。

| 版 | 最短より短い | 最短と同じ | 最短より長い | 全47手番での手順の長さ |
| --- | ---: | ---: | ---: | ---: |
| 旧版 | 46 | 0 | 0 | 3手 |
| 公開版 | 46 | 0 | 0 | 3手 |
| 修正版 | 0 | 19 | 27 | 5〜37手 |

受け方が抵抗を尽くさなければ、最善を尽くした場合よりも早く勝敗が決まる。
旧版と公開版の3手の手順は、どの応手に対しても3手で勝てることを意味しない。

### 最短手数の確定に追加の探索が必要だった局面

[公開版との`lishogi`の短時間対局で指した第5ペア第2局の546手目](direct-screlu-check-branches.md)では、初回の `any` で公開版は3手、修正版は37手の手順を表示した。
初手はどちらも `8e10g` だった。
`shortest` では3つの版とも27手以内に詰むことを確認したが、訪問数の上限に達したため、27手が最短かどうかまでは分からなかった。

追加の探索では3つの版がともに最短27手と確定した。
公開版と修正版はどちらも28,056,988回の訪問で最短手順を復元し、27手すべてが一致した。
旧版は最短手数の確定後に訪問数の上限に達した。
旧版が表示した27手は、それまでに詰ませられると確認した手順（`line=upper_bound`）だった。
最短手順の復元に成功したという報告（`line=restored`）はなかった。

## 結論

詰み探索が表示する手順を修正した版で47手番すべての詰みを再確認できた。
公開版が `any` で示した3手を最短手数として扱うと、この47手番ではすべて過小評価になる。
修正版でも `any` の手順は最短手数より長くなることがあるので、詰むまでの手数には `shortest` で確定した値を使う。

今回は過去に詰みを確認できた手番を対象にした。
詰みの表示手順を変えた影響を調べたもので、旧版で不明だった手番に詰みがあったかどうかや、通常対局での棋力の変化はこの測定からは分からない。
