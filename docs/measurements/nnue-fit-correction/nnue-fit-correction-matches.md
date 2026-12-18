# 第1〜第3世代の評価関数で、自己対局の結果から駒位置表を補正した効果を比べる

## 目的

自己対局の勝敗を予測する損失が小さくなると、実際の対局でも勝ちやすくなるかを調べる。
各世代の評価関数の学習に使った自己対局を教師データとし、駒の種類と位置に応じて点数を与える[駒位置表の補正量を推定](nnue-fit-correction-replay.md)した。
各世代で補正前の重みを基準とし、升ごとに補正した重みと、未成の龍馬だけ補正量を全升でそろえた重みをそれぞれ候補とした。
[設計書](../../plans/archived/nnue-fit-correction.md)に従い、勝敗に加えて飛車と角行の働きを比較した。麒麟の働きと配置、人間の上位者との駒配置の違いも併記し、補正後に歩兵や仲人の取り合いがどう変わるかも調べた。

## コマンドライン

### 重みと対局実行器を用意する

[補正量の再推定](nnue-fit-correction-replay.md#コマンドライン)で作った補正結果を保存した一時ディレクトリの絶対パスを環境変数`MINASE_FIT_RUNS`に指定する。
この記録を含むリポジトリのルートからBashで実行する。作業機ではメモリの使用量を制限するコマンド`compute`を使った。ほかの環境では各行の先頭の`compute`を省ける。
はじめに3世代の出力を照合する。各世代の基準と候補の重みには、ファイルごとに求めたSHA-256を名前に使い、同じディレクトリにまとめる。

```bash
set -euo pipefail
src=$PWD/docs/measurements/nnue-fit-correction/nnue-fit-correction-replay
fit=${MINASE_FIT_RUNS:?}
nets=$fit/networks
mkdir "$nets"
for n in 1 2 3; do
    run=$fit/gen$n
    cmp "$src/gen$n.json" "$run/result/summary.json"
    for bin in "$run/base.bin" "$run/result/fitted.bin" "$run/result/mean-horse.bin"; do
        digest=$(sha256sum < "$bin" | cut -d' ' -f1)
        ln "$bin" "$nets/$digest.bin"
    done
done
```

次に、対局の進行と棋譜の保存を担う対局実行器を用意する。着手を選ぶ対局エンジンと対局実行器の両方に、メモリ管理ライブラリmimallocのビルド時刻が埋め込まれる。
同じ環境で実行ファイルを再現するため、元のビルド時刻を`SOURCE_DATE_EPOCH`で指定した。ここで指定する日時は測定時刻と異なる。

```bash
set -euo pipefail
fit=${MINASE_FIT_RUNS:?}
dir=$fit/source34
mkdir -p data/matches
mkdir "$dir"
test "$(git rev-parse v3.4.0^{commit})" = d20cf2216435b701eee4809bf77c1999a06159af
test "$(git rev-parse v3.6.0^{commit})" = 00e498ebf8e5a5330e6feebcedfdc94e069cb472
git archive v3.4.0 .cargo Cargo.toml Cargo.lock README.md crates | tar -xf - -C "$dir"
(
    cd "$dir"
    compute env SOURCE_DATE_EPOCH=1795342977 cargo build --locked --release --bin minase
)
echo "84647d24cf215c67d4213d7be47c5191b48c8b568d056c7d1cdfd9696cc8effb  $dir/target/release/minase" | sha256sum -c
```

対局エンジンのビルドは対局実行器が行う。実行ファイルが`target/match-cache/`にあれば、そのファイルを使う。
各対局のコマンドでは、対局実行器がエンジンをビルドする場合に備えて`SOURCE_DATE_EPOCH=1797449176`を指定した。
測定時はRustの依存パッケージを取得済みだったため`CARGO_NET_OFFLINE=true`を付けた。
コアの割り当てとファイルの照合は作業機の環境に合わせている。プロセッサやコンパイラが変わると実行ファイルのSHA-256は一致しないことがある。

### 対局記録から勝敗と駒の働きを集計する

「[結果](#結果)」の最初の表で各比較の名前を選ぶと、その対局を実行するコマンドを参照できる。
[事前に決めた6比較](nnue-fit-correction-replay/matrix.json)をすべて実行した後、[駒の働きを調べるプログラム](../adhoc/direct-screlu-piece-mobility/replay.rs)をビルドし、[集計用スクリプト](nnue-fit-correction-replay/measure.py)で各ペアの結果を数え直す。
集計用スクリプトは測定に使った重み、実行ファイル、開始手順の一致を検査する。結果の`matches.json`には、得点の分布、得点率の区間、手数上限に達した局を含むペアの番号、駒の働きを記録する。
人間の棋譜を使うのは、後述の駒配置の比較に限った。

```bash
set -euo pipefail
fit=${MINASE_FIT_RUNS:?}
d=$fit/mobility
mkdir "$d"
work=$PWD
src=$work/docs/measurements/adhoc/direct-screlu-piece-mobility
cp "$src/replay.rs" "$d/replay.rs"
cat >"$d/Cargo.toml" <<EOF
[package]
name = "mobility"
version = "0.1.0"
edition = "2024"

[[bin]]
name = "mobility"
path = "replay.rs"

[dependencies]
minase-core = { path = "$work/crates/minase-core" }
serde_json = "=1.0.157"
[workspace]
EOF
compute cargo build --release --manifest-path "$d/Cargo.toml"
src=docs/measurements/nnue-fit-correction/nnue-fit-correction-replay
compute python3 -I "$src/measure.py" "$d/target/release/mobility" > "$fit/matches.json"
```

駒の取り合いは、[駒の点数を集計する処理](../adhoc/direct-screlu-capture-value/value.py)で調べる。
測定名の後に、全体の点差、歩兵と仲人を取った点差、そのうち初期配置の獅子で取った点差を、それぞれ400局分の合計で出力する。結果の表ではこれらを対局数で割った。続いて100手未満で終局した局数を出力する。
末尾の4列は、候補が取った未成の歩兵と仲人、基準が取った未成の歩兵と仲人の枚数をこの順に示す。

```bash
set -euo pipefail
compute python3 -I - <<'PY'
import json
from pathlib import Path
from runpy import run_path

base = Path("docs/measurements")
api = run_path(str(base / "nnue-outcome-regression/nnue-outcome-regression-fit/placement_distance.py"))
price = run_path("docs/audits/gen3-network-against-v2-6-0-2026-12-06/analyze.py")["value"]
track = run_path(str(base / "adhoc/direct-screlu-capture-value/value.py"))["track"]
start = api["parse_board"](api["START"])
plan = json.loads((base / "nnue-fit-correction/nnue-fit-correction-replay/matrix.json").read_bytes())
for trial in plan["trials"]:
    folder = Path("data/matches", trial["name"], "pairs")
    total = small = lion = early = 0
    counts = [{"P": 0, "I": 0} for _ in range(2)]
    for i in range(1, 201):
        pair = json.loads((folder / f"{i:020}.json").read_bytes())
        assert pair["pair_number"] == i and len(pair["games"]) == 2
        opening = pair["opening"]["moves"]
        for j, game in enumerate(pair["games"]):
            assert game["candidate_color"] == ("black", "white")[j]
            moves = opening + [t["response"]["usi"] for t in game["turns"]]
            early += len(moves) < 100
            sides = track(api, price, start, moves[:100], len(opening))[0]["end"]
            for k, side in enumerate(sides):
                sign = 1 if j == k else -1
                total += sign * sum(take + gain for take, gain, _ in side["ledger"].values())
                for name, n in side["targets"].items():
                    actor, victim = name.split(".")
                    if victim in ("P", "I"):
                        points = sign * n * price(victim, False)
                        small += points
                        counts[int(j != k)][victim] += n
                        if actor == "N":
                            lion += points
    counts_flat = [side[victim] for side in counts for victim in ("P", "I")]
    print(trial["name"], total, small, lion, early, *counts_flat)
PY
```

### 人間の上位者との配置の違いを調べる

駒配置の比較には、[人間の上位者の棋譜から集計した分布](../adhoc/piece-placement-census.md)を使う。
リポジトリ外の`data/piece-placement-census/counts.json`を用意し、下のスクリプトで各局の駒配置を数え、[配置の距離を求める処理](../nnue-outcome-regression/nnue-outcome-regression-fit/placement_distance.py)を使って集計する。

```bash
set -euo pipefail
echo "d418851ff6ec126333e98d6defc416dc9d4330d4863fd14085fddd172e1ddd37  data/piece-placement-census/counts.json" | sha256sum -c
script=docs/measurements/adhoc/direct-screlu-combined-vs-v350-stc/fixed.py
reference=docs/measurements/nnue-outcome-regression/nnue-outcome-regression-fit/placement_distance.py
for name in nnue-fit-correction-gen1-fitted-nodes20000 \
            nnue-fit-correction-gen1-mean-horse-nodes20000 \
            nnue-fit-correction-gen2-fitted-nodes20000 \
            nnue-fit-correction-gen2-mean-horse-nodes20000 \
            nnue-fit-correction-gen3-fitted-nodes20000 \
            nnue-fit-correction-gen3-mean-horse-nodes20000; do
    compute python3 -I "$script" "$reference" "$name" 200
done
```

## エンジン

対局エンジンは両者ともminase v3.6.0（`00e498ebf8e5a5330e6feebcedfdc94e069cb472`）を使った。将棋の通信規約USIの設定項目`EvalFile`で指定する重みだけを替えた。
[同時摂動確率近似法による第3世代用の探索係数](../adhoc/nnue-gen3-search-retune.md)をすべての比較で用い、各世代や補正後の重みに合わせた再調整は行わなかった。
持ち時間を設けないので、時間配分の違いによる効果はこの比較では分からない。

## 環境

2026年12月19日にIntel Core Ultra 7 265KF（物理・論理ともに20コア、主記憶30.9 GiB）で測定した。0〜16番のコアで最大10局を並行して進めた。
Rust 1.100.0、GCC 16.2.1、Python 3.14.10、NumPy 2.5.5を使った。
両者のスレッド数は各1、置換表は各256 MiBで、投了と相手の手番での先読みを無効にした。

中将棋の規則セットは`lishogi`で、1手あたりの探索量を2万ノードに制限した。
乱数の種`6813210000000`から得た開始手順200組を6比較で共通に使った。同じ開始手順から先後を入れ替えて指した2局を1ペアとする。

各比較であらかじめ決めた200ペアを指し、途中の成績で測定を止めることはしなかった。

第1世代の升ごとの補正を測った時間帯には、別のノード数固定の対局と棋譜の再生も行った。これらには今回の対局と重ならない17〜19番のコアを使った。

## 結果

### 候補の得点率

勝ち1点、引き分け0.5点、負け0点として、各ペアでの候補の平均得点を1標本とした。
どちらかの対局が4,096手に達して勝敗が決まらなかったペアを除くと、延べ1,200ペアのうち1,197ペアが残った。
全2,400局で時間切れ、不正着手、エンジンの異常終了、応答タイムアウト、着手の拒否はなかった。
最後の列では、除外したペアも戻した。結果が確定した局の得点はそのまま使い、打ち切った局だけをすべて候補の負けとした場合と、すべて勝ちとした場合の得点率を求めた。

| 比較 | 有効ペア | 勝ち | 負け | 引き分け | 得点率 | 同時信頼区間 | 打ち切りを含む範囲 |
| --- | ---: | ---: | ---: | ---: | ---: | ---: | ---: |
| [第1世代・升ごと](nnue-fit-correction-gen1-fitted-nodes20000.md) | 199 | 346 | 52 | 0 | 86.93% | 82.82%〜91.05% | 86.50%〜86.75% |
| [第1世代・龍馬一律](nnue-fit-correction-gen1-mean-horse-nodes20000.md) | 200 | 359 | 41 | 0 | 89.75% | 85.86%〜93.64% | 89.75% |
| [第2世代・升ごと](nnue-fit-correction-gen2-fitted-nodes20000.md) | 200 | 335 | 65 | 0 | 83.75% | 78.90%〜88.60% | 83.75% |
| [第2世代・龍馬一律](nnue-fit-correction-gen2-mean-horse-nodes20000.md) | 199 | 335 | 61 | 2 | 84.42% | 79.96%〜88.89% | 84.25%〜84.50% |
| [第3世代・升ごと](nnue-fit-correction-gen3-fitted-nodes20000.md) | 200 | 304 | 96 | 0 | 76.00% | 70.55%〜81.45% | 76.00% |
| [第3世代・龍馬一律](nnue-fit-correction-gen3-mean-horse-nodes20000.md) | 199 | 322 | 76 | 0 | 80.90% | 76.07%〜85.74% | 80.75%〜81.00% |

同時信頼区間を求めるときは、異なる開始手順を独立と仮定した。有効ペアの平均得点の不偏分散を有効ペア数で割り、平方根を取った値を標準誤差とした。
ボンフェローニ補正で6比較の両端に誤差確率を均等に配分した。標準正規分布の上側確率が`0.05 / 12`となる値（約2.6383）を標準誤差に掛け、得点率の上下にその幅を取った。
正規近似が十分に成り立つ場合、6区間全体で約95%以上の信頼水準となる。

各比較は同じ世代の基準との対局である。異なる世代の得点率を引いても、世代間で直接対局した場合の強さの差は求まらない。
また、同じ世代の2候補はそれぞれ基準と指したため、候補間の直接対局の勝率も分からない。

### 飛車と角行の働き

打ち切りを含む全400局で、[飛車または角行の働きが限られた局](../adhoc/direct-screlu-piece-mobility.md)を数えた。
開始手順を含む21〜100手目に、自分が指す直前の盤面で同じ未成の駒を追い、次の3つの働きがすべて欠けた状態が自分の20手番以上にわたって連続すれば、その駒の働きが限られていたとした。

1. 移動後に敵駒の利きが届かない移動先がある。
2. 敵駒に利いている。
3. 敵駒に狙われた味方の駒を守っている。

「飛車か角行」「飛車」「角行」の3列は対局数を示す。同じ対局で飛車と角行の両方が該当しても、「飛車か角行」の列では1局と数えた。
後の3列では、初期位置にあった駒が成った後も同じ1枚として追い、160手目までに一度でも敵駒を取った枚数を数えた。最大は飛車と角行が各800枚、麒麟が400枚である。

| 比較 | 側 | 飛車か角行 | 飛車 | 角行 | 敵駒を取った飛車 | 敵駒を取った角行 | 敵駒を取った麒麟 |
| --- | --- | ---: | ---: | ---: | ---: | ---: | ---: |
| 第1世代・升ごと | 候補 | 46 | 17 | 33 | 388 | 289 | 116 |
| 第1世代・升ごと | 基準 | 72 | 37 | 52 | 276 | 478 | 128 |
| 第1世代・龍馬一律 | 候補 | 41 | 16 | 30 | 369 | 258 | 97 |
| 第1世代・龍馬一律 | 基準 | 68 | 25 | 60 | 297 | 499 | 152 |
| 第2世代・升ごと | 候補 | 102 | 8 | 99 | 381 | 301 | 117 |
| 第2世代・升ごと | 基準 | 52 | 19 | 45 | 355 | 495 | 145 |
| 第2世代・龍馬一律 | 候補 | 68 | 6 | 66 | 365 | 313 | 99 |
| 第2世代・龍馬一律 | 基準 | 66 | 25 | 56 | 353 | 503 | 146 |
| 第3世代・升ごと | 候補 | 64 | 12 | 59 | 421 | 371 | 186 |
| 第3世代・升ごと | 基準 | 82 | 33 | 68 | 348 | 444 | 175 |
| 第3世代・龍馬一律 | 候補 | 44 | 4 | 42 | 423 | 324 | 174 |
| 第3世代・龍馬一律 | 基準 | 84 | 41 | 71 | 362 | 443 | 181 |

### 麒麟の働きと駒の配置

未成の麒麟の位置を、開始手順を含めて20手後から96手後まで4手ごとに数えた。割合の分母は、その側に未成の麒麟があった延べ観測回数である。
盤は持ち主から見た向きにそろえ、8筋の自陣最下段と右端の1〜2筋を調べた。働きが限られた局の数え方は飛車や角行と同じである。

| 比較 | 側 | 麒麟の観測回数 | 自陣最下段の8筋 | 右端の1〜2筋 | 麒麟の働きが限られた局 | 人間の上位者との距離 |
| --- | --- | ---: | ---: | ---: | ---: | ---: |
| 第1世代・升ごと | 候補 | 7,676 | 0.53% | 0.00% | 12 | 0.2712 |
| 第1世代・升ごと | 基準 | 7,639 | 0.92% | 0.24% | 29 | 0.2787 |
| 第1世代・龍馬一律 | 候補 | 7,635 | 0.37% | 0.01% | 17 | 0.2740 |
| 第1世代・龍馬一律 | 基準 | 7,734 | 0.35% | 0.19% | 25 | 0.2801 |
| 第2世代・升ごと | 候補 | 7,540 | 0.70% | 0.00% | 10 | 0.2363 |
| 第2世代・升ごと | 基準 | 7,628 | 0.31% | 0.04% | 35 | 0.2928 |
| 第2世代・龍馬一律 | 候補 | 7,665 | 0.52% | 0.00% | 19 | 0.2457 |
| 第2世代・龍馬一律 | 基準 | 7,647 | 0.29% | 0.03% | 34 | 0.2910 |
| 第3世代・升ごと | 候補 | 7,152 | 0.15% | 0.00% | 9 | 0.2358 |
| 第3世代・升ごと | 基準 | 7,522 | 0.31% | 0.12% | 21 | 0.3000 |
| 第3世代・龍馬一律 | 候補 | 7,261 | 0.06% | 0.01% | 6 | 0.2304 |
| 第3世代・龍馬一律 | 基準 | 7,604 | 0.29% | 0.03% | 19 | 0.2988 |

「人間の上位者との距離」は、未成の駒の位置を20〜59手、60〜99手、100〜159手の3区間と21駒種に分け、人間の上位者との総変動距離を63通りで平均した値である。
4の倍数の手数で観測し、144升での出現割合の差の絶対値の合計を2で割って総変動距離を求めた。
距離が小さいほど配置が似ている。配置の良否や駒が働いたかどうかは、距離だけからは判断できない。

### 歩兵と仲人を取った枚数と駒の損得

[駒を1枚除いたときの評価値](nnue-fit-correction-replay.md#駒を除いたときの評価値の変化)を調べたところ、補正後には、どの世代でも味方の歩兵や仲人を除くと評価値が上がる例が増えた。
そこで、補正後の側が実戦でも歩兵や仲人を失いやすいかを確かめるため、設計書で定めた比較に加え、序盤に歩兵や仲人をどれだけ取り合ったかを調べた。表の各列は、開始手順を含めて100手目までに取った未成の駒の枚数を400局で合計したものである。

| 比較 | 候補が取った歩兵 | 候補が取った仲人 | 基準が取った歩兵 | 基準が取った仲人 |
| --- | ---: | ---: | ---: | ---: |
| 第1世代・升ごと | 392 | 58 | 2,265 | 526 |
| 第1世代・龍馬一律 | 415 | 57 | 2,158 | 510 |
| 第2世代・升ごと | 465 | 74 | 2,192 | 510 |
| 第2世代・龍馬一律 | 518 | 73 | 2,106 | 481 |
| 第3世代・升ごと | 517 | 67 | 2,208 | 526 |
| 第3世代・龍馬一律 | 602 | 93 | 2,091 | 506 |

開始手順を含めて100手を指し終えた局面で、候補側に残った[駒の点数](../adhoc/direct-screlu-capture-value.md)の合計から基準側の合計を引いた。
100手に届かず終局したときは最終局面を使った。開始手順で生じた差は先後を入れ替えた2局の合計で相殺される。
次の表の点数は全400局での1局あたりの平均である。点数は歩兵を100点、仲人を125点とし、王駒は0点とした。ほかの駒の点数は上記の参照先に従った。

「歩兵と仲人」では、未成の歩兵と仲人を取った点数から相手に取られた点数を引いた。「うち獅子による差」には、双方が初期配置の獅子で取った分だけを示した。
「残り」は全体から「歩兵と仲人」を引いた値で、ほかの駒の取り合いと成りによる増減を含む。各列を独立に丸めた。

| 比較 | 全体（点） | 歩兵と仲人（点） | うち獅子による差（点） | 残り（点） | 100手未満の局数 |
| --- | ---: | ---: | ---: | ---: | ---: |
| 第1世代・升ごと | −452.2 | −614.5 | −423.7 | +162.3 | 0 |
| 第1世代・龍馬一律 | −428.1 | −577.3 | −394.7 | +149.2 | 0 |
| 第2世代・升ごと | −481.1 | −568.0 | −378.1 | +86.9 | 0 |
| 第2世代・龍馬一律 | −485.0 | −524.5 | −352.6 | +39.6 | 2 |
| 第3世代・升ごと | −525.9 | −566.2 | −373.3 | +40.3 | 0 |
| 第3世代・龍馬一律 | −441.8 | −501.3 | −337.7 | +59.5 | 0 |

この点数には駒の位置や利き、詰みまでの距離は反映されない。歩兵と仲人の点数に差が生じても、どの駒の補正がその差を生んだか、歩兵や仲人の取り合いが勝敗にどう影響したかは切り分けられない。

### 勝敗の予測と対局結果

[判定用の対局での予測損失](nnue-fit-correction-replay.md#予測損失と過去の補正との一致)の差は、候補の値から基準の値を引いて求めた。負の値は補正後に予測損失が下がったことを示す。
最後の2列は飛車または角行の働きが限られた対局数の再掲である。

| 比較 | 予測損失の差 | 得点率 | 飛車か角行の働きが限られた局（候補） | 同（基準） |
| --- | ---: | ---: | ---: | ---: |
| 第1世代・升ごと | −0.010460 | 86.93% | 46 | 72 |
| 第1世代・龍馬一律 | −0.010189 | 89.75% | 41 | 68 |
| 第2世代・升ごと | −0.012865 | 83.75% | 102 | 52 |
| 第2世代・龍馬一律 | −0.012708 | 84.42% | 68 | 66 |
| 第3世代・升ごと | −0.012761 | 76.00% | 64 | 82 |
| 第3世代・龍馬一律 | −0.012631 | 80.90% | 44 | 84 |

同じ基準を使っても、対戦する候補が変われば基準側の指し手も変わりうる。各駒の働きと配置は、この組み合わせで観測した値である。勝敗にその駒だけがどれほど寄与したかは分からない。

## 結論

第1〜第3世代のいずれも、自己対局の結果から補正量を求め直すと、勝敗の予測損失が下がり、同じ世代の補正前の重みに勝ち越した。得点率は76.00〜89.75%で、6つの同時信頼区間の下端はすべて50%を上回った。

一方、予測損失の小さいほうが対局でも高得点を得たわけではない。どの世代でも、損失は升ごとに補正した側が小さく、補正前を相手にした得点率は龍馬の補正をそろえた側が高かった。2候補を直接対局させていないので、この差だけで優劣を決めることはできない。

また、6比較とも補正後の側が100手目までに取った歩兵と仲人は相手より少なく、駒の損得を点数で比べると平均で428.1〜525.9点の駒損だった。飛車か角行の働きが限られた局は第1世代と第3世代で減り、第2世代では増えた。したがって、すべての世代に共通する勝ち越しを、序盤の駒得や飛車か角行の働きが限られた局の減少だけでは説明できない。

今回は1手に読む局面数と探索係数をそろえ、補正の効果を世代ごとに測った。別の世代や旧系列の補正版に対する棋力、持ち時間を定めた対局での採否は、この検証の対象に含まれない。
