# 評価関数の後段を替えた2案を同じ探索量で比べる

## 目的

第3世代に使った教師ファイル129本から43本を選び、それで学習した評価関数を基準に、出力を計算する層の構造を替えた2案を調べた。
[要素積のまとめ方を変えた案C2](../nnue-loss-and-layerstack-revision/nnue-loss-and-layerstack-revision-phase2-selection.md)と[駒数によって出力部を切り替える案C3](../nnue-loss-and-layerstack-revision/nnue-loss-and-layerstack-revision-phase3-selection.md)は、短い持ち時間での対局でいずれも採用されなかった。
性能コア1個で毎秒の探索局面数を5回ずつ測ったときの中央値の比は、基準に対してそれぞれ0.8521と0.8215だった。

どちらも探索が遅くなったため、同じ持ち時間では基準より読める局面が少なかった可能性がある。
そこで、同じ開始手順で1手に読む局面数の上限を両者とも2万ノードにそろえ、各候補が基準に勝ち越すか、短時間の対局と比べて候補の得点率がどう変わるかを調べた。
この2案を試したのは第3世代を学習した後であり、ここで基準にした重みも公開時の第3世代とは学習条件が違う。
この測定は、当時の2案を採用するかどうかの再判定には使わない。

## コマンドライン

学習済みの重みと当時の短時間対局の記録が残るリポジトリ本体のルートで実行する。`work` にはこの文書がある作業ツリーを指定する。
[測定条件](nnue-archive-folded-and-buckets/policy.json)には、`origin` に当時の短時間対局のディレクトリ名を、`name` に今回の対局のディレクトリ名を記した。
`training` は重みと学習設定を保存したディレクトリ、`binary` は当時使ったエンジンの実行ファイルのSHA-256である。
C2とC3の候補と基準の実行ファイル計4本を `target/match-cache` 以下に置く。
C3では、コミット `bf0a9f41` のソースコードを確認し、学習状態をNumPyで読み出す。
[集計用のプログラム](nnue-archive-folded-and-buckets/compare.py)は各対局で使ったコミットと、実行ファイルと重みのSHA-256を照合し、手順、先後、両エンジンに与えた乱数の種を1ペアずつ突き合わせる。

当時のエンジン同士をminase v3.4.0の対局実行器で対局させた。
[勝敗と駒配置の集計](direct-screlu-combined-vs-v350-stc/fixed.py)には `fixed.py` を使った。
`compute` は測定機でメモリ使用量を制限する。
`base` はこの文書があるディレクトリ、`src` は集計用のプログラムがあるディレクトリである。

```bash
set -euo pipefail
work=$PWD/data/worktrees/direct-screlu-search-coefficients
base=$work/docs/measurements/adhoc
src=$base/nnue-archive-folded-and-buckets
plan=$src/policy.json
runner=$PWD/data/strength-20261213/runner-3.4.0/minase
api=$work/docs/measurements/nnue-outcome-regression/nnue-outcome-regression-fit/placement_distance.py
printf '%s  %s\n' "$(jq -er .runner_sha256 "$plan")" "$runner" | sha256sum -c
git grep -n 'const LAYER_STACK_BUCKETS: usize = 4;' bf0a9f41 -- crates/minase/src/eval/nnue/network/layer_stack.rs
compute env OPENBLAS_NUM_THREADS=1 python3 -I - <<'PY'
import numpy as np
with np.load("data/nnue-loss-and-layerstack-revision/c3-43/latest.npz", allow_pickle=False) as z:
    assert z["buckets"].item() == 4
PY
nets=$(mktemp -d)
mapfile -t keys < <(jq -er '.new_runs[]' "$plan")
for key in "${keys[@]}"
do
    name=$(jq -er --arg k "$key" '.tests[$k].name' "$plan")
    read -r count cores < <(jq -r --arg k "$key" '.jobs[$k] | @tsv' "$src/allocation.json")
    seed=$(jq -er --arg k "$key" '.tests[$k].seed' "$plan")
    options=()
    for role in candidate baseline
    do
        read -r commit binary sha origin < <(jq -r --arg k "$key" --arg r "$role" \
            '.tests[$k][$r] | [.commit,.binary,.network,.training] | @tsv' "$plan")
        printf '%s  %s\n' "$binary" "target/match-cache/$commit/minase" | sha256sum -c
        cp "$origin/nnue.bin" "$nets/$sha.bin"
        printf '%s  %s\n' "$sha" "$nets/$sha.bin" | sha256sum -c
        options+=("--$role" "commit:$commit" "--$role-option" "EvalFile=$nets/$sha.bin")
    done
    test ! -e "data/matches/$name"
    test ! -e "data/matches/$name.log"
    compute env CARGO_BUILD_JOBS=4 CARGO_NET_OFFLINE=true taskset -c "$cores" "$runner" \
        match run --run-dir "data/matches/$name" --seed "$seed" "${options[@]}" \
        --rules lishogi --each nodes=20000 --concurrency "$count" elo --pairs 400 \
        >"data/matches/$name.log" 2>&1
    compute python3 -I "$base/direct-screlu-combined-vs-v350-stc/fixed.py" "$api" "$name" 400
done
compute python3 -I "$src/compare.py" both
```

勝敗に加え、飛角と麒麟が長く働かない局の数も調べた。C2の400ペアが終わった時点で、[集計プログラム](direct-screlu-piece-mobility/mobility.py)が100ペアと200ペアだけを受け付けたため、最初の集計は1局も書き出さずに止まった。
集計用の複製で件数の条件だけを400ペアに替え、C2とC3の全対局の棋譜を読み出した。Rustで棋譜を再生し、着手前に動ける升がなかった回数と、その最長の連続回数をPythonの集計と照合した。駒の利きはRustで調べた。
次のコマンドは各候補について、候補側、基準側の順に、飛角と麒麟が働かなかった局数を示す。

```bash
set -euo pipefail
work=$PWD/data/worktrees/direct-screlu-search-coefficients
base=$work/docs/measurements/adhoc
src=$base/nnue-archive-folded-and-buckets
api=$work/docs/measurements/nnue-outcome-regression/nnue-outcome-regression-fit/placement_distance.py
old=$base/direct-screlu-piece-mobility
mob=$(mktemp -d)
cp "$old"/*.py "$mob/"
sed 's/^    assert n in (100, 200)$/    assert n == 400/' "$old/mobility.py" > "$mob/mobility400.py"
printf '%s  %s\n' 8f564fdcd1d0c4812e1ed64a832e0612c605238c4cc0af305e36014705eadd9a \
    "$mob/mobility400.py" | sha256sum -c
compute /usr/bin/bash "$old/build.sh" "$mob"
mapfile -t runs < <(jq -er '.tests[].name' "$src/policy.json")
for n in "${runs[@]}"
do
    compute python3 -I "$mob/mobility400.py" "$api" "$mob" "$n"
    compute python3 -I "$mob/count.py" "$mob" "$n"
    compute python3 -I "$mob/verify.py" "$mob" "$api" "$n"
    compute env OPENBLAS_NUM_THREADS=1 python3 -I "$mob/impact.py" "$mob" "$n=$n"
    jq -e '.n == 400' "$mob/$n=$n.impact.json" > /dev/null
    jq '[.a,.b][] | [.either_inactive[0],.kirin_inactive[0]] | map(. * 800 | round)' \
        "$mob/$n=$n.impact.json"
    jq '.difference | [.either_inactive, .kirin_inactive]' "$mob/$n=$n.impact.json"
done
```

## エンジン

基準には[損失と換算尺度の比較](direct-screlu-archived-recipes.md)でQDと呼んだ重みを使った。
教師ファイル43本は第3世代の129本から3本ごとに選んだ。
基準と両候補で、各ファイルのSHA-256、教師の前処理、学習時の乱数の種と学習率の設定を照合した。
どれも損失にカルバック・ライブラー情報量、教師の評価値を勝率に換算する尺度に1,039.58を使い、25,496回更新した後の重みを用いた。

基準では、第1層の出力を2つずつ掛け合わせて次の層に渡す。
候補C2では、その積を、盤面を鏡に映した関係にある部分の積と足し合わせ、次の層で重みを共有した。
もう一つの候補C3では、盤上の駒の総数が25枚以下、26〜50枚、51〜75枚、76枚以上のどれに当たるかによって駒位置表と後段の重みを切り替えた。
学習の設定ファイルで区分数を示す `arguments.buckets` は基準と両候補でいずれも1だが、C3が使う区分の数は当時の実装で4に固定されていた。
C3の学習状態を保存したファイルでも区分数は4で、重みファイルの先頭にある駒位置表の区分数も `PSQT=4` となっている。
基準とC2では `PSQT=1` だった。

各対局で、候補と基準は当時と同じコミットと重みを使い、探索係数は替えていない。
対局実行器にも両エンジンにも対局規則 `lishogi` を指定し、1スレッド、置換表256 MiB、先読みと投了なしとした。

| 対局 | 側 | コミット | 実行ファイルのSHA-256 | 重みのSHA-256 |
|---|---|---|---|---|
| C2 | 候補 | `1aac191ef4ca86822d4a61349bb40a9ea21c5376` | `afdbcfcfc0d198d67995c1af55ffe73d9b9f53a218bbbf875a8c9a4830a1a325` | `b65228a36eb939c5816fe81f41c307ce918e5014903f43d4b75c111a761701a7` |
| C2 | 基準 | `3d039ce76a59640f3c0906df717d578ef0572de1` | `7757e6020e435e677e9d27092ed06dd3898b073630b86c7229d414d1c5d1af8a` | `d225fc33274b01396022c7995e9e02e4acf576e5bd447db6271987cf249d74c3` |
| C3 | 候補 | `bf0a9f4168920bdbfdcb45ce539c9ef0a6031e75` | `190aec7ef2063d6e529f80b6e4b054adb5cf8006d1c2a21ed3e6e72669f4411f` | `df162b9a440d6d071b098e025445b10d80a7816d175a989b1ae4dc6618767ff7` |
| C3 | 基準 | `d95749ff5b4c6ef9e917cfc48bec670739c76233` | `89aeef98e9b5bf2569b3e295f0252d373b36a0083ddbb9b20f243e3792261e86` | `d225fc33274b01396022c7995e9e02e4acf576e5bd447db6271987cf249d74c3` |

## 環境

2026年12月18日に、Intel Core Ultra 7 265KFの作業機で実行した。物理コアと論理コアはともに20個、メモリは30.9 GiBだった。
2万ノードの対局では、C2にCPU 14〜18、C3にCPU 13〜18を割り当て、それぞれ最大5局、最大6局を同時に進めた。
今回の対局実行器の累計経過時間はC2が2,066.2秒、C3が1,839.7秒だった。並行した作業が異なるので、経過時間から探索速度を比べることはしなかった。

## 結果

### 比較方法

当時の短時間対局では持ち時間を各10秒とし、1手指すたびに0.1秒を加算した。2種類の候補それぞれで、当時と同じ400通りの開始手順を用いた。先後を替えた2局を1ペアとする。
勝ちを1点、引き分けを0.5点、負けを0点とした。ペアのいずれかの対局を手数上限の4,096手で打ち切ったときは、当該条件での勝敗からそのペアを除いた。
候補ごとに、2万ノードでの得点率と50%との差、また、当時の短時間対局の得点率との差を調べた。
前者は2万ノードで両局とも打ち切りがなかったペア、後者は両条件の計4局で打ち切りがなかったペアに限り、ペアごとに差を取って平均した。
差の標本標準偏差をペア数の平方根で割った値を標準誤差とし、その1.96倍を平均の両側に取った区間を個別の95%信頼区間とした。

判定には、全400ペアに基づく4つの差の同時95%信頼区間を使った。
打ち切った対局だけに0点か1点を置き、差の下限と上限を求めた。
下限の平均からはその標準誤差の約2.498倍を引き、上限の平均には上限の標準誤差の同じ倍数を足した。
4つの差の両側を合わせて8つの端点を求めるため、正規近似とボンフェローニ法で片側の確率を0.05/8とした。下限が正か、上限が負のときだけ差の向きを判定した。

### 対局成績

次の表の棋力差の括弧内は[各対局の個別の95%信頼区間](../../guides/sprt.md#統計的手続き)である。ペンタノミアル度数は、候補の2局の合計得点が0、0.5、1、1.5、2点だったペアの数を順に示す。
今回の2万ノードの両条件で不正な着手、合法手の拒否、異常終了、応答の時間切れ、持ち時間切れはすべて0件だった。

| 候補 | 条件 | 有効ペア | 破棄ペア | 成績 | 得点率 | 棋力差（Elo） | ペンタノミアル度数 |
|---|---|---:|---:|---|---:|---:|---|
| C2 | 短時間 | 399 | 1 | 357勝384敗57分 | 48.31% | −11.8（−32.5〜+8.9） | `[71, 31, 213, 22, 62]` |
| C2 | 2万ノード | 400 | 0 | 353勝407敗40分 | 46.63% | −23.5（−45.3〜−1.9） | `[90, 18, 211, 18, 63]` |
| C3 | 短時間 | 395 | 5 | 312勝413敗65分 | 43.61% | −44.7（−66.1〜−23.6） | `[93, 32, 199, 25, 46]` |
| C3 | 2万ノード | 399 | 1 | 366勝403敗29分 | 47.68% | −16.1（−38.9〜+6.5） | `[93, 16, 202, 11, 77]` |

次の表では差をパーセントポイントで示す。「全400ペアの範囲」は、打ち切った対局の扱いで平均が取り得る幅で、標本のばらつきは含まない。

| 候補 | 比較 | ペア数 | 平均 | 個別の95%信頼区間 | 全400ペアの範囲 | 同時95%信頼区間 |
|---|---|---:|---:|---:|---:|---:|
| C2 | 50%との差 | 400 | −3.38 | −6.48〜−0.27 | −3.38〜−3.38 | −7.33〜+0.58 |
| C2 | 短時間との差 | 399 | −1.69 | −5.88〜+2.49 | −1.69〜−1.56 | −7.01〜+3.77 |
| C3 | 50%との差 | 399 | −2.32 | −5.58〜+0.94 | −2.31〜−2.19 | −6.46〜+1.97 |
| C3 | 短時間との差 | 394 | +4.31 | −0.03〜+8.66 | +3.75〜+4.50 | −1.78〜+10.00 |

### 読みの深さと駒の働き

各条件で手数上限に達した対局も含めた。深さ1の反復を完了できなかった手だけを除いて、各手で最後に完了した深さの平均を求めた。1回の探索で読み進める深さの上限は256手である。

| 候補 | 条件 | 側 | 着手数 | 深さ1未完了 | 深さの上限到達 | 平均の深さ（手） |
|---|---|---|---:|---:|---:|---:|
| C2 | 短時間 | 候補 | 178,765 | 0 | 0 | 16.16 |
| C2 | 短時間 | 基準 | 178,785 | 0 | 0 | 16.10 |
| C2 | 2万ノード | 候補 | 147,615 | 0 | 1 | 11.03 |
| C2 | 2万ノード | 基準 | 147,642 | 0 | 0 | 11.05 |
| C3 | 短時間 | 候補 | 191,371 | 0 | 4 | 17.05 |
| C3 | 短時間 | 基準 | 191,423 | 0 | 2 | 16.97 |
| C3 | 2万ノード | 候補 | 158,021 | 0 | 0 | 11.09 |
| C3 | 2万ノード | 基準 | 158,038 | 0 | 0 | 11.15 |

2万ノードでは、第222ペア第2局の418手目に後手のC2が探索の深さの上限に達し、この対局はC2の負けとなった。
短時間対局でC3と基準が探索の深さの上限に達した6手はすべて第265ペア第2局の930〜941手目に集中した。該当した各1局は対局の手数上限に達していないため、勝敗に含めた。全800局の平均は、1局の勝ち負けを入れ替えても最大0.125パーセントポイントしか変わらない。

2万ノードでの対局について、20〜159手目の[人間の上位者との駒配置の距離](../direct-screlu-evaluation/direct-screlu-evaluation-placement.md)を求めた。
敵の利かない升へ動けず、敵駒に利かず、相手が狙う味方の駒も守っていないとき、その駒が働いていないとみなした。
右の2列には、21〜100手目に同じ未成駒が自分の20手番以上続けて働いていなかった局数を示す。
[飛車と角行は合わせて集計した](direct-screlu-piece-mobility.md)。母数は各800局である。

| 候補 | 側 | 配置の距離 | 飛角（局） | 麒麟（局） |
|---|---|---:|---:|---:|
| C2 | 候補 | 0.3078 | 140 | 14 |
| C2 | 基準 | 0.3006 | 117 | 16 |
| C3 | 候補 | 0.3020 | 127 | 9 |
| C3 | 基準 | 0.2988 | 142 | 9 |

次の表は、該当した局の割合について候補から基準を引いた差をパーセントポイントで示す。
各案の400ペアから復元抽出で400ペアを選び直す操作を1万回繰り返し、差の2.5パーセンタイルと97.5パーセンタイルを括弧内に記した。
この区間は駒ごとの差を記述するためのもので、勝敗の判定には使っていない。

| 候補 | 飛角 | 麒麟 |
|---|---:|---:|
| C2 | +2.88（−0.50〜+6.13） | −0.25（−1.50〜+1.00） |
| C3 | −1.87（−5.50〜+1.87） | 0.00（−1.00〜+1.00） |

## 結論

1手2万ノードでは、C2もC3も基準に負け越した。C2では個別の95%信頼区間で見ると得点率が50%を下回るが、事前に決めた4つの比較の同時95%信頼区間はいずれも0を含む。
C3では同じ開始手順で決着した394ペアに限ると短時間より4.31パーセントポイント上がった。短時間での負け越しには探索速度の低下が影響した可能性があるが、探索量をそろえれば基準を上回るという根拠は得られなかった。

飛車か角行が長く働かなかった局は、基準に比べてC2で23局多く、C3では15局少なかった。どちらも差の区間は0を含み、この指標だけで勝敗の違いを説明するのは難しい。
また、どちらの構造も公開時の第3世代には使われていない。この結果から、第3世代とそれ以前の評価関数に棋力差が生じた理由は判断できない。
