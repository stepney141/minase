# 駒を失うと評価が上がる現象と序中盤の点数の補正

## 目的

[駒を1枚ずつ取り除いた診断](../direct-screlu-evaluation/direct-screlu-evaluation-removal.md)では、歩兵や仲人を失った側の評価がかえって上がる例が多かった。
この現象を逆転と呼び、同じ局面で[序中盤の点数の補正](../../plans/archived/nnue-outcome-regression.md)の前後を比べ、逆転の発生件数と解消件数を調べる。

## コマンドライン

[重みの比較](direct-screlu-correction-and-piece-removal/source.py)では、履歴から取り出した3ファイルについて、全体のSHA-256と、先頭192バイトのヘッダに記録された本体の検査和を確かめてから各配列の要素を比べる。
[元の測定用プログラム](../direct-screlu-evaluation/direct-screlu-evaluation-removal/removal.rs)に[変更を加え](direct-screlu-correction-and-piece-removal/removal.patch)、当時の評価処理を使って第3世代の代わりに補正前の重みを読み、補正の前後で逆転の有無が変わった件数を数えるようにした。
[照合用スクリプト](direct-screlu-correction-and-piece-removal/compare.py)は、[現行実装で測った値](direct-screlu-correction-and-piece-removal/removal-final.csv)と[当時の実装で測り直した値](direct-screlu-correction-and-piece-removal/lineage.csv)のうち、共通の重みを使った部分が一致することを確かめ、駒種別の件数を集計する。
リポジトリのルートで次のコマンドを実行する。

```bash
set -euo pipefail
src=$PWD/docs/measurements/adhoc/direct-screlu-correction-and-piece-removal
probe=$PWD/docs/measurements/direct-screlu-evaluation/direct-screlu-evaluation-removal/removal.rs
d=$(mktemp -d)
python3 -I "$src/source.py" "$d"
cp "$probe" "$d/"
(cd "$d" && git apply "$src/removal.patch")
mkdir "$d/src"
git archive da460a24865724dab055aed94e5c5aadae0e2929 | tar -x -C "$d/src"
cp "$d/removal.rs" "$d/src/crates/minase/src/bin/lineage.rs"
(cd "$d/src" && CARGO_BUILD_JOBS=2 cargo build --locked --offline --release -p minase --bin lineage)
pos=data/audits/gen3-network-against-v2-6-0-2026-12-06/positions.json
time taskset -c 19 "$d/src/target/release/lineage" "$pos" \
  "$d/before.bin" "$d/corrected.bin" "$d/v260.bin" > "$d/lineage.csv"
python3 -I "$src/compare.py" "$src/removal-final.csv" "$d/lineage.csv"
```

## エンジン

旧系列の評価関数は、駒の種類と位置に応じて点数を足す線形の項と、駒の組合せを捉える非線形の項の和を使う。
v2.6.0の後に[線形の項を駒の価値で初期化して学び直したもの](../nnue-material-linear-init/nnue-material-linear-init-noninferiority-ltc.md)を「補正前」、そこから序中盤の駒の位置に対する点数を対局結果に合わせて直したものを「補正版」と呼ぶ。
[補正版とv2.6.0の直接対局](../direct-screlu-evaluation/direct-screlu-evaluation-corrected-vs-v260-stc.md)だけでは再学習と補正の影響を分けられないので、次の3つの重みを同じ評価処理にかけた。

| 重み | 取り出したコミット | 同じファイルを内蔵するコミット | ファイル全体のSHA-256 |
|---|---|---|---|
| v2.6.0 | `bac8e2c9` | `f0a83cff`、`b8bebfb3` | `faa5fbe262745363caa55f7516b38bffdf183182ac9d1b9c66f2645194f3a985` |
| 補正前 | `dab97464` | `6d47da2a` | `5257f374be3b79a6c29591044399831e6961c2289d0db44a93f764c88318f1ed` |
| 補正版 | `da460a24` | `5ea52649` | `9915da2407177ae7d0d4ccff062e57a1a1077ff5ab4e3bba48695fecfaf3c877` |

補正版のコミット`da460a24865724dab055aed94e5c5aadae0e2929`の評価処理に当時のファイルをそのまま渡した。
照合の対象は、現行のコミット`e057548780ba86738fd1c25bcd67ab24b49b7430`で形式を変換して測定した補正版とv2.6.0の値である。

入力は[HaChuとの対局](../../audits/gen3-network-against-v2-6-0-2026-12-06.md)でminaseが勝った120局から取った12,127局面で、入力ファイルのSHA-256は`a712acb3fadc5086c1e3d7aa677853188094c7037d8075a918297fba34ec8e72`である。
[規則コード](../../rules/chu-shogi.md)`L1,L3,P0,P5,P6,R2,E1,E2`で着手を再生し、王駒を除く盤上の駒を1枚ずつ取り除いて、手番と先獅子の情報を保ったまま取り除いた駒の持ち主の視点から静的評価を求めた。
また、初期配置から先手の同じ種類の駒をすべて取り除き、先手から見た評価値の変化も調べた。
点数の単位はエンジンが出力するセンチポーンである。

## 環境

2026年12月13日にIntel Core Ultra 7 265KF（物理20コア、メモリ30.9 GiB）の作業機でRust 1.100.0とPython 3.14.10を使った。
静的評価は1コアに固定し、別の測定プログラムのビルドと並行して行った。
探索や乱数は使わなかった。

## 結果

補正の前後で変わったのは、序中盤の点数13,680個のうち6,016個と検査和だけだった。
終盤の点数13,680個、第1層、出力層、探索用の駒価値には違いがなかった。
一方、v2.6.0と補正版の間では、第1層の重み1,751,040個のうち1,201,228個が異なり、第1層のバイアスも128個すべてが異なった。
したがって、補正の影響を調べるには補正直前の版との比較が必要になる。

各版の対局時の条件も確認した。
3つの重みを取り出した各コミットと`5ea52649`では、探索と時間配分などの係数104項目について、名前、取得関数、既定値、許容範囲がすべて一致した。

補正前と補正版で同じ駒を取り除いた結果を次の表に示す。
取り除いた後の評価が元の評価より高ければ逆転とし、同点は含めなかった。
「発生」は補正後にだけ逆転した件数、「解消」は補正前にだけ逆転した件数である。
歩兵と仲人は未成のものを数え、成駒は「その他」に含めた。

| 駒 | 除去件数 | 補正前の逆転件数 | 補正後の逆転件数 | 発生 | 解消 |
|---|---:|---:|---:|---:|---:|
| 歩兵 | 194,049 | 9,768 | 84,312 | 74,557 | 13 |
| 仲人 | 24,408 | 30 | 11,831 | 11,801 | 0 |
| その他 | 562,466 | 0 | 0 | 0 | 0 |
| 全体 | 780,923 | 9,798 | 96,143 | 86,358 | 13 |

補正前後で逆転の割合は、歩兵で5.03%から43.45%、仲人で0.12%から48.47%となった。
初期配置の評価は補正前も補正版も先手から見て+32点だった。
先手の歩兵12枚をまとめて取り除いたときの変化は補正前が−384点、補正版が+249点で、仲人2枚をまとめて取り除いたときの変化は順に−149点、+42点だった。

全局面を再生でき、除外やエラーはなかった。
補正版とv2.6.0の測定値は、初期配置と駒種別の集計のいずれも現行実装とすべて一致した。
静的評価の測定に8.44秒かかった。

## 結論

今回の標本では、序中盤の点数を補正したことで歩兵と仲人を失った側の評価が上がる例が増えた。
盤上から駒を取り除く操作は実戦の着手と異なるため、逆転の件数から駒を捨てる手の頻度や勝敗への影響は判断できない。
