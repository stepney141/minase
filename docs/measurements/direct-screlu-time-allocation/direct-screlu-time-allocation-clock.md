# 時間配分の変更前後で長い着手列と残り時間の少ない局面を検査する

## 目的

[通常対局の時間配分](../../plans/archived/direct-screlu-time-allocation.md)を変更する前後で、長い着手列の送信を始める直前から着手を返すまでの時間を比べる。4,096手の棋譜を1手ずつ進め、探索を1ノードに制限して通信や局面の読み込みなどにかかる時間を測る。
また、時間の配分と打ち切り上限を求める式を共有するαβ探索とモンテカルロ木探索について、残り時間が少ない場合も制限時間内に合法手を返すかを調べる。

## コマンドライン

この記録を含むリポジトリのルートで、時間配分を変更する前の版を基準、変更後の版を候補としてビルドする。後の対局に使う対局実行器もここでビルドする。
同じソースでも、メモリの確保に使うmimallocに埋め込む日時が違うと実行ファイルのSHA-256が変わる。再現できるよう、日時を `SOURCE_DATE_EPOCH` で指定した。
`compute` は測定機でメモリ使用量を制限するコマンドである。

αβ探索用の評価関数は[保存した係数と度数](../adhoc/direct-screlu-outcome-replay.md#保存した係数と度数を使う)から復元する。
別途、[短時間の予備対局](../adhoc/direct-screlu-clock-parameters-mean-horse-legacy-search-stc.md)で保存した第12ペアの棋譜と、[モンテカルロ木探索で使ったモデル](../mcts-search-gpu-speedup/mcts-search-gpu-speedup-bundle-ltc.md)を用意する。
[検査用スクリプト](direct-screlu-time-allocation-clock/clock.py)は棋譜と2種類の探索に使う重みのSHA-256を確認し、各局面の応答時間、着手と停止理由を `clock.jsonl` に書き出す。

```bash
set -euo pipefail
mkdir -p data
base=$(mktemp -d "$PWD/data/compare-XXXXXXXX")
while read -r rev epoch sha kind; do
    src="$base/source-$rev"
    mkdir "$src"
    git archive "$rev" .cargo Cargo.toml Cargo.lock README.md crates | tar -xf - -C "$src"
    (
        cd "$src"
        compute env CARGO_TARGET_DIR="$src/target" SOURCE_DATE_EPOCH="$epoch" cargo build --locked --release --bin minase </dev/null
    )
    if [[ $kind == runner ]]; then
        dest="$base/data/strength-20261213/runner-3.4.0"
    else
        test "$kind" = engine
        dest="$base/target/match-cache/$rev"
    fi
    mkdir -p "$(dirname "$dest")"
    mkdir "$dest"
    cp "$src/target/release/minase" "$dest/minase"
    echo "$sha  $dest/minase" | sha256sum -c
    if [[ $kind == engine ]]; then
        echo "$sha" > "$dest/minase.sha256"
    fi
done <<'BUILDS'
d20cf2216435b701eee4809bf77c1999a06159af 1795342977 84647d24cf215c67d4213d7be47c5191b48c8b568d056c7d1cdfd9696cc8effb runner
4983d9a9818a02ac2273f3ebee580aadd38277ed 1797449096 0205578667b6b15ab6417b1da6b36ca09566a3e0ba61203332ef8fbd4f3e57e2 engine
d934e642fca4ff6d1f3513c5bbc8cb0cf396ca24 1797449096 f0664ae4d4e19d73e69891ea4587c011712532afaadb9c3b9343c2dc7275b285 engine
BUILDS
mkdir -p "$base/data/matches"
printf '%s\n' "$base"
repo=$PWD
src=$repo/docs/measurements/direct-screlu-time-allocation/direct-screlu-time-allocation-clock
old=docs/measurements/adhoc/direct-screlu-outcome-replay
convert=docs/measurements/direct-screlu-evaluation/direct-screlu-evaluation-compatibility/convert.py
mkdir "$base/net"
compute python3 -I "$old/rebuild.py" "$old/fit.json" "$old/counts.json" "$convert" "$base/net"
net=$base/net/546d2085eeadd7bf54f4e2d3dbe777cdbf6e77698ce3187377b17a2cf3f483c7.bin
sha256sum "$net"
source tools/train/zero/env.sh
export XDG_CACHE_HOME=$HOME/.cache
compute taskset -c 0 nice -n 19 timeout --kill-after=15 1200 python3 -u -I -B "$src/clock.py" \
  --baseline "$base/target/match-cache/4983d9a9818a02ac2273f3ebee580aadd38277ed/minase" \
  --candidate "$base/target/match-cache/d934e642fca4ff6d1f3513c5bbc8cb0cf396ca24/minase" \
  --nnue "$net" --model data/nets/rl1-cycle-0032-u8f16.onnx \
  --pair data/matches/direct-screlu-clock-parameters-mean-horse-legacy-search-stc/pairs/00000000000000000012.json \
  --out "$base/clock.jsonl"
```

## エンジン

基準は `4983d9a9818a02ac2273f3ebee580aadd38277ed`、候補は `d934e642fca4ff6d1f3513c5bbc8cb0cf396ca24` である。
両者の差分は `params.rs` の時間配分に関わる17項目だけである。
候補の全104項目の既定値がv2.6.0と一致した。各項目の名前、順序、値を読み出す関数、許容範囲は基準と同じだった。

両版とも通常のリリース構成を使った。規則は `lishogi`、探索は1スレッド、置換表は256 MiBとし、先読みと投了は無効にした。
αβ探索には、未成の龍馬の補正量を全升でそろえた重みを使った。
モンテカルロ木探索にはTensorRTを使い、評価値の換算に使う `NnCpPerLogit` は1072.6529541015625、一度に評価する局面数の上限は16とした。

| 対象 | SHA-256 |
| --- | --- |
| 基準 | `0205578667b6b15ab6417b1da6b36ca09566a3e0ba61203332ef8fbd4f3e57e2` |
| 候補 | `f0664ae4d4e19d73e69891ea4587c011712532afaadb9c3b9343c2dc7275b285` |
| 対局実行器 | `84647d24cf215c67d4213d7be47c5191b48c8b568d056c7d1cdfd9696cc8effb` |
| αβ探索の重み | `546d2085eeadd7bf54f4e2d3dbe777cdbf6e77698ce3187377b17a2cf3f483c7` |
| モンテカルロ木探索の重み | `1c3c0589885b65b38f1fb37bd219b41e552a178d2862f7218b4338816f4c0a37` |
| 予備対局の第12ペア | `74602d76cd88ef09418f10b753a6c2eb2323368a463b618cdd01dbb63fbca76c` |

## 環境

2026年12月19日、測定機 `whitebase` でほかの重い処理を止め、Intel Core Ultra 7 265KFの0番のコアで検査した。メモリは30.9 GiBである。
ビルドにはRust 1.100.0とGCC 16.2.1、時計の検査にはPython 3.14.10を使った。

GPUはNVIDIA GeForce RTX 3060 Tiで、ドライバーは620.73.04を使用した。推論環境にはONNX Runtime 1.31.1、TensorRT 10.14.1.48、CUDA Runtime 13.0.96を用いた。
測定機の更新で、稼働中のカーネルモジュールとインストール済みのユーザー空間のライブラリの版が異なっていた。稼働中のモジュールと同じ版の `nvidia-utils` パッケージの署名を確かめ、検査を実行するシェルの `LD_LIBRARY_PATH` と `PATH` で、展開したライブラリと実行ファイルを優先した。上の手順ではカーネルモジュールとユーザー空間のライブラリの版がそろっていることを前提とする。

## 結果

将棋の通信規約USIの `position` を送る直前から、着手を示す `bestmove` を受け取るまでの実経過時間を測った。
これにはパイプを使った通信、局面の読み込み、探索の準備、探索と応答の出力が含まれる。
新しい対局を示す `usinewgame` には応答がないので、続けて `isready` を送り、準備完了を示す `readyok` を待ってから計測を始めた。対局ごとの探索状態を消去する時間は計測に含めていない。
実際の対局では `usinewgame` の直後にこの待ち合わせを行わないので、本測定に先立って行う短時間と長時間の各20ペアの対局でも、各エンジンの最初の思考時間を分けて集計する。
計測後に、返された着手を基準のエンジンが列挙した合法手と照合した。

### 長い対局で1手を返すのにかかった時間

第12ペア第2局を使い、αβ探索で開始局面から4,096手後までの計4,097局面を順に調べた。各局面で探索を1ノードに制限する `go nodes 1` を送った。全局面で、ノード数の上限に達したことを示す `nodes` が停止理由として返った。
表では応答時間をミリ秒で、最大値を記録した時点を手数で示す。

| 測定値 | 基準 | 候補 |
| --- | ---: | ---: |
| 開始局面 | 10.269 | 10.355 |
| 末尾100局面の中央値 | 10.714 | 10.607 |
| 末尾100局面の最大値 | 11.166 | 11.085 |
| 全局面の最大値 | 14.597 | 13.746 |
| 最大値を記録した時点の手数（手） | 2,752 | 2,420 |

### 時計を使ったときの応答

αβ探索とモンテカルロ木探索で、持ち時間を指定したときの応答を調べた。第12ペア第2局の開始局面、100手後、300手後、400手後はいずれも先手番である。表の各欄には、この4局面での応答時間の最大値を示す。
加算の条件で着手に使えるのは先手の残り時間だけであり、加算分は着手の後に時計に加わる。秒読みの条件では、残り時間に1秒を足した値が上限となる。
加算のある条件では、両者に最初の持ち時間が残る場合と加算分だけが残る場合を試した。残り時間の差によって思考時間の目安を短くする `TimeAdvantage` の働きを調べるため、先手だけに加算分が残る場合も試した。秒読みでは持ち時間を使い切った場合と残っている場合を比べた。
表では残り時間、上限、応答時間をミリ秒で示す。

| 時計 | 先手の残り時間 | 後手の残り時間 | 上限 | αβの基準 | αβの候補 | モンテカルロ木探索の基準 | モンテカルロ木探索の候補 |
| --- | ---: | ---: | ---: | ---: | ---: | ---: | ---: |
| 10秒＋0.1秒 | 10,000 | 10,000 | 10,000 | 938.268 | 485.862 | 344.865 | 344.099 |
| 10秒＋0.1秒 | 100 | 100 | 100 | 53.379 | 43.501 | 51.974 | 54.949 |
| 10秒＋0.1秒 | 100 | 10,000 | 100 | 32.823 | 43.206 | 14.407 | 22.126 |
| 60秒＋0.2秒 | 60,000 | 60,000 | 60,000 | 4,105.333 | 3,292.010 | 1,677.977 | 1,632.956 |
| 60秒＋0.2秒 | 200 | 200 | 200 | 63.319 | 103.265 | 91.927 | 102.150 |
| 60秒＋0.2秒 | 200 | 60,000 | 200 | 62.924 | 93.370 | 24.306 | 31.593 |
| 秒読み1秒 | 10,000 | 10,000 | 11,000 | 1,260.872 | 1,522.972 | 1,056.015 | 1,039.257 |
| 秒読み1秒 | 0 | 0 | 1,000 | 979.707 | 978.902 | 980.266 | 980.272 |

## 結論

長い着手列を使った検査では、両版とも4,097局面すべてで30ミリ秒未満で着手を返した。時計を使った検査では、2つの版と2種類の探索方式について、8条件で4局面ずつ調べた。計128回の応答にも時間の超過や不正な着手はなかった。検査を通過したので、同時に10局を進める事前対局に移る。今回の検査だけでは、ほかの局面や負荷の下でも時間切れが起きないとはいえない。
