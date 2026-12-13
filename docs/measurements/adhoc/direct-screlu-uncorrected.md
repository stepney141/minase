# 序中盤の点数の補正が人間の対局での形勢判断と選ぶ手に及ぼす影響

## 目的

[序中盤の点数の補正](direct-screlu-correction-and-piece-removal.md)によって、盤上から歩兵や仲人を取り除くと、それらを失った側の評価がかえって上がる例が増えた。
駒を失うときに限らず、実戦での形勢判断や指し手が補正によってどれだけ変わるかを調べた。
補正以外の条件を揃えて、[人間同士の対局から取り出した11,273局面](direct-screlu-human-games.md)で、勝者を有利と見る割合と人間の実際の着手との一致率を比べた。

## コマンドライン

補正前の重みを履歴から取り出し、[変換後の評価値を当時の実行ファイルと照合した](direct-screlu-uncorrected/verify.py)。
変換の検証に使ったのは[HaChuとの対局](../../audits/gen3-network-against-v2-6-0-2026-12-06.md)でminaseが勝った120局の12,127局面である。
次に人間同士の対局から取った11,273局面を[前回と同じ手順で探索し](direct-screlu-human-games/measure.py)、補正前後を比べた。
前回は異なる形式の重みを比べたので、今回は[集計処理](direct-screlu-human-games/compare.py)の形式の検査だけを`Direct`同士の比較に合わせて変更した。

[人間の棋譜を使った測定](direct-screlu-human-games.md)の続きとして、局面と補正版の探索結果を保存したディレクトリをシェル変数`d`で指定し、リポジトリのルートから実行する。

```bash
set -euo pipefail
h=$d
d=$(mktemp -d)
work=$PWD/data/worktrees/direct-screlu-search-coefficients
src=$work/docs/measurements/adhoc
engine=target/match-cache/e057548780ba86738fd1c25bcd67ab24b49b7430/minase
net=d45c5cb256bf20f9aa9c5357154eed5296e88c820f2f96edd00423cfdb505264
ref=d7a1edb63e8acab062eb24cc52fb137a610ffc8a94243c7a75f42c89e13f5451
mkdir "$d/nets"
cp "data/direct-screlu-evaluation/$ref.bin" "$d/nets/"
mkdir "$d/source"
git archive dab974640967939cc3ef73fcfec4dba6dcce0775 | tar -x -C "$d/source"
(cd "$d/source" && CARGO_BUILD_JOBS=1 taskset -c 17 nice -n 19 cargo build --locked --offline --release -p minase --bin minase)
sha256sum "$d/source/target/release/minase"
taskset -c 17 nice -n 19 python3 -I "$src/direct-screlu-uncorrected/verify.py" "$work" "$d" "$d/nets"
echo "$net  $d/nets/$net.bin" | sha256sum -c
echo "7c96519496e3dcb0e87c269a28eed76d7557aac361a9f237085c9eae6373f24d  $engine" | sha256sum -c
echo "5e302f94d62e58982548bd2dde628c54fa0fbc67844224f9a2c1d796be4ecac3  $h/selected.jsonl" | sha256sum -c
echo "b188ac65bd5acffd433ccf7b3ff94b2b78006697326566e8e8f746712179b81d  $h/$ref.jsonl" | sha256sum -c
taskset -c 17 nice -n 19 python3 -I "$src/direct-screlu-human-games/measure.py" "$engine" "$h/selected.jsonl" "$d/nets/$net.bin" "$d/$net.jsonl"
sed 's/("LayerStack", "Direct")/("Direct", "Direct")/' "$src/direct-screlu-human-games/compare.py" > "$d/compare.py"
taskset -c 17 nice -n 19 python3 -I "$d/compare.py" "$h/selected.jsonl" "$d/$net.jsonl" "$h/$ref.jsonl"
```

## エンジン

補正前の重みは`dab97464`に同梱されたファイルで、`6d47da2a`のものと同一だった。
変換前の重みのSHA-256は`5257f374be3b79a6c29591044399831e6961c2289d0db44a93f764c88318f1ed`、当時のコードから作った実行ファイルのSHA-256は`9cc0c25241959a2e54deca83ffa639f1653b437263c627bd8f528af135fae0e3`である。
補正版と違うのは検査和と、駒の種類・位置ごとに定めた序中盤の点数だけだった。

人間の対局の探索には、両方ともコミット`e057548780ba86738fd1c25bcd67ab24b49b7430`の実行ファイルを使った。
上のコマンドの`net`と`ref`はそれぞれ[形式を変換した](../direct-screlu-evaluation/direct-screlu-evaluation-compatibility.md)補正前と補正版の重みのSHA-256である。
補正前の探索結果のSHA-256は`e7f8682259260a66ef4319e7f694b2bb20d8a0820b99cea6c66b46071a1cb120`だった。

## 環境

2026年12月14日にIntel Core Ultra 7 265KFで測定した。
補正前には論理コア17番、補正版には18番を使った。
人間の棋譜の探索は`lishogi`規則、1スレッド、置換表32 MiBで行い、各局面で探索の履歴を消して2万局面まで読ませた。
全局面で指し手を得るため、投了の閾値は99,999とした。

## 結果

HaChuとの対局から取った12,127局面すべてで、補正前の静的評価値とそのうちの非線形項が変換の前後で一致した。
補正後も非線形項は全件一致したが、手番側から見た静的評価値は12,109局面で変わった。
補正版の値から補正前の値を引いた差は−1,062点から+852点だった。

### 実際に勝った側の評価

人間の対局では、先手の手番なら40手後と100手後、後手の手番なら41手後と101手後の局面を調べた。
勝敗が決まった対局から時間切れを除いた。
評価値が正なら手番側を、負なら相手を有利とし、0なら互角とした。
この評価値とは別に、実際に勝った側を有利と見たときに1点、互角なら0.5点、相手を有利と見たときに0点として得点率を求めた。
探索前は静的評価値、探索後は最後に読み終えた深さでの評価値を使った。

| 手数の目安 | 対局の範囲 | 局数 | 補正前（静的評価） | 補正版（静的評価） | 補正前（探索後） | 補正版（探索後） |
| ---: | --- | ---: | ---: | ---: | ---: | ---: |
| 40 | 全体 | 5,356 | 66.19% | 64.83% | 66.86% | 65.17% |
| 40 | レーティング差100以内 | 1,307 | 61.67% | 58.45% | 61.97% | 58.76% |
| 100 | 全体 | 4,079 | 71.92% | 72.59% | 72.36% | 73.04% |
| 100 | レーティング差100以内 | 1,004 | 66.88% | 65.64% | 66.68% | 66.78% |

対局の顔ぶれが変わる影響を除くため、100手付近の比較に使った4,079局だけで40手付近を集計し直した。
この場合も探索後の得点率は補正前の64.28%から補正版の63.31%に下がった。
同じ4,079局でも、補正による変化の向きは40手付近と100手付近で異なった。

### 実際に指した手との一致

ここでは引き分けと時間切れも含め、手番側の対局前レーティングが2,000以上の局面を上位者との比較に使った。
選ぶ手が変わった局面は全員を対象に数え、上位者との一致率の分母には上位者の手番の局面数を使った。

| 手数の目安 | 全局面数 | 補正で選ぶ手が変わった局面数 | 上位者の手番 | 補正前の一致数（率） | 補正版の一致数（率） |
| ---: | ---: | ---: | ---: | ---: | ---: |
| 40 | 6,495 | 5,072（78.09%） | 1,727 | 256（14.82%） | 206（11.93%） |
| 100 | 4,778 | 2,984（62.45%） | 1,462 | 329（22.50%） | 276（18.88%） |

## 結論

序中盤の点数を補正すると、40手付近では勝者についての得点率が下がり、100手付近では全体でわずかに上がった。
ただし100手付近でもレーティング差100以内に限ると、得点率は静的評価で下がり、探索後はほとんど変わらなかった。
どちらの時点でも補正前のほうが上位者と同じ手を選ぶことが多かった。
ただし、人間の実際の手が最善だったかはこの測定では分からない。
補正が棋力に及ぼす影響を調べるには、ほかの条件を揃えて補正前と補正版を直接対局させる必要がある。
