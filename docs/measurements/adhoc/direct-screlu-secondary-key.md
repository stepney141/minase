# 静かな手の順序に使う駒位置表を差し替えた探索の検証

## 目的

[旧型の評価関数で学習後に加えた補正](direct-screlu-correction-by-piece.md)は、序中盤の駒位置表の点数を変える。補正前の重みをU、補正後の重みをCと呼ぶ。
駒位置表は、先の手を読まずに局面に付ける点数である静的評価値の計算に使う。
また、敵駒を取らない手を静かな手と呼び、探索の途中で静かな手を読む順序を決めるときにも、この表を使う。

補正がこの2か所でそれぞれどのように効くかを対局で調べるため、調査専用の実行ファイル `order-u` と `order-c` を用意した。
ここでは、同じ重みと表を使えば通常のエンジンと探索結果が一致することと、手の順序を決めるための表だけを替えれば探索結果が変わることを確かめた。

## コマンドライン

[量子化の検算](direct-screlu-quantization.md#コマンドライン)を実行した後、その手順で指定した測定記録のディレクトリ `base` と、検算に使った作業ディレクトリ `d` を使う。
[補正後の旧型と第3世代の対局](direct-screlu-corrected-vs-gen3-nodes20000.md)と[補正前の旧型と第3世代の対局](nnue-archive-unadjusted-vs-gen3-nodes20000.md)の保存記録と、両方の対局で使ったエンジンのキャッシュが必要である。
以下は主作業ツリーのルートで実行する。`compute` は測定機で使用メモリを制限するコマンドである。
最初に重みを変換して照合し、対局用の2つの実行ファイルと、手の順序を集計する `probe` をビルドする。
次に、探索履歴を毎回初期化する場合と引き継ぐ場合の2通りで棋譜を読み直し、探索結果と調べた手番までの手順の重複を確認する。

```bash
set -euo pipefail
src=$base/adhoc/direct-screlu-secondary-key
quiet=$(mktemp -d)
nets=$quiet/nets
conv=$base/direct-screlu-evaluation/direct-screlu-evaluation-compatibility
mkdir "$nets"
cp "$src"/{policy.json,build.sh,prepare.py,replay.py,check.py} "$quiet/"
compute python3 -I - "$d/run" "$nets" "$conv" "$quiet" <<'PY'
from hashlib import sha256
import json
from pathlib import Path
import runpy
import sys

raw, files, conv, work = map(Path, sys.argv[1:])
convert = runpy.run_path(str(conv / "convert.py"))["convert"]
spec = json.loads((work / "policy.json").read_bytes())
for key, name in [("u", "before"), ("c", "corrected")]:
    encoded = convert((raw / (name + ".bin")).read_bytes())
    digest = spec["converted_sha256"][key]
    assert sha256(encoded).hexdigest() == digest
    (files / (digest + ".bin")).write_bytes(encoded)
PY
compute /usr/bin/bash "$quiet/build.sh" "$quiet" "$d/run" "$nets" "$conv"
exe=target/match-cache/$(jq -er .commit "$quiet/policy.json")/minase
echo "$(jq -er .binary "$quiet/policy.json")  $exe" | sha256sum -c
for mode in fresh retained; do
    compute python3 -I "$quiet/replay.py" "$quiet" "$nets" \
        "$base/adhoc/direct-screlu-resignation" "$exe" "$mode" > "$quiet/$mode.jsonl"
done
compute python3 -I "$quiet/check.py" "$quiet" > "$quiet/result.json"
cmp "$src/result.json" "$quiet/result.json"
cat "$quiet/build.json"
compute python3 -I - "$quiet" <<'PY'
import json
from pathlib import Path
import runpy
import sys

d = Path(sys.argv[1])
samples = runpy.run_path(str(d / "replay.py"))["samples"]
names = json.loads((d / "policy.json").read_bytes())["folders"]
for mode in ("fresh", "retained"):
    histories = [
        tuple(history)
        for key in ("gc3", "rug")
        for _, group in samples(Path("data/matches", names[key]), mode)
        for history, _ in group
    ]
    print(mode, len(histories), len(set(histories)))
PY
```

`build.sh` は `git archive` で抽出したソースに `prepare.py` が変更を加えたものを、`cargo build --locked --offline --release -j 2 -p minase` でビルドする。
コンパイラや対象のCPUが異なると、生成した実行ファイルのSHA-256が変わり得る。

## エンジン

コミット `e057548780ba86738fd1c25bcd67ab24b49b7430` を変更せずにビルドした実行ファイルを通常のエンジンとした。
規則は `lishogi`、1手2万ノード、1スレッド、置換表256 MiBとし、投了と相手の手番での先読みを無効にした。
UとCの違いは、序中盤の駒位置表の13,680項目のうち6,016項目の値に限られる。

`crates/minase/src/search/alphabeta/ordering.rs` の `MovePickerStage::Quiets` では、置換表の手など、すでに別の段階で扱った手を除き、手の履歴や王手、相手の利きの変化などから最初の点数を付ける。
同点なら、その駒を動かしたときの駒位置表の点数の増分を比べ、それでも同点なら生成順に調べる。
ここでの増分は手番側から見た値で、成る手では成った後の駒種を使う。盤上の駒の残り枚数に応じて序中盤と終盤の点数を補間し、1点未満の端数も切り捨てずに比べる。
探索を始める局面での手の並べ替えと静止探索では、この同点の比較は使わない。

`order-u` と `order-c` で変更したのは、`crates/minase/src/eval/nnue/network/direct.rs` の `DirectNetwork::quiet_move_delta` が移動元と移動先の点数を読む部分だけである。
`order-u` にはUの表を、`order-c` にはCの表を埋め込んだ。どちらも静的評価に使う重みは、対局用の通信規約USIの設定項目 `EvalFile` で指定する。
調査用の `probe` は、各手について両方の表で増分を計算し、通常の実装で得る値が指定した重みの表と一致することを確かめる。
さらに、どちらの増分を採用するかを切り替えて、2つの対局用の実行ファイルと同じ読み筋になるかを検査する。
`probe` で同点の手の順序を集計するときは、静的評価と同じ表を使って探索し、各手の増分を計算する表をもう一方に切り替えた場合と比べた。

| 実行ファイル | 用途 | SHA-256 |
|---|---|---|
| 通常のエンジン | 比較の基準 | `7c96519496e3dcb0e87c269a28eed76d7557aac361a9f237085c9eae6373f24d` |
| `order-u` | 静かな手の同点はUで解消 | `964651109347d5eb1e2f7ce57c5df0edd071f282953c202d32474e3b4d774f73` |
| `order-c` | 静かな手の同点はCで解消 | `8ef4ef63c5f5f2e41d4441ee01b0342d23875313225fd19665faf8fe0a2ec9c2` |
| `probe` | 同点と逆転の調査 | `31de7aa80895ff92d6adabc0e62374cf8dfcd2711bd34a2e2da1e2bb17b9ec36` |

各重みのSHA-256は[測定条件](direct-screlu-secondary-key/policy.json)の `converted_sha256` にある。

## 環境

2026年12月16日にIntel Core Ultra 7 265KFで測定した。ビルドにはRust 1.100.0を使った。
探索には19番のコアを使い、別のコアで並行して対局を行ったため、所要時間は比べない。

## 結果

### 通常の実装と一致した範囲

CとUがそれぞれ第3世代と対局した棋譜で、CまたはUが指した手番を調べた。
探索の履歴表と置換表を毎回初期化する比較では、各対局の第1〜8ペアを使った。
先後を入れ替えた2局のそれぞれで、対象の側にとって最初の手番、中央の手番、最後から5番目の手番を選んだ。
手番が偶数個あるときは、中央の2手番のうち後の手番を使った。
CとUのそれぞれで8ペアの16局から3手番ずつを選び、計48手番を調べた。
両者の棋譜には同じ開始手順が含まれる。延べ96手番で、その手番に至る指し手の列は80通りだった。

探索を引き継ぐ比較では、各対局の第1ペアの2局で、対象の側の最初の手番から最後の手番まで順に探索した。
この場合の指し手の列は延べ917手番で915通りだった。
いずれも開始手順とそこから実際に指された手を与えた。探索が棋譜と異なる手を選んでも、次の手番では元の棋譜どおりの局面を与えた。

静的評価と同点の解消に同じ表を使ったとき、どちらの条件でも、調べたすべての手番で通常のエンジンと結果が一致した。
[検算結果](direct-screlu-secondary-key/result.json)では、最善手のほか、完了した各反復の深さ、累積ノード数、評価値および読み筋を照合した。
探索を引き継いだ場合は、棋譜に記録された深さ、評価値、指し手とも一致した。
履歴表と置換表を毎回初期化した場合は、2種類の重みと2種類の表を組み合わせた4通りで、`probe` でもそれぞれの対局用の実行ファイルと全反復の結果が一致した。

### 同点を解消する表だけを替えたときの変化

静的評価には表の左端の列に示した重みを使い、同点を解消する表だけをもう一方の表に替えた。
反復数は、静的評価と同じ表を使ったときに完了した反復の延べ数である。
「変化あり」は反復数かいずれかの反復の結果が変わった手番数を指す。
右の5列は、各条件で最後に完了した反復を比べ、項目ごとに値が異なった手番を数えた。

| 静的評価 | 探索の履歴 | 手番数 | 反復数 | 変化あり | ノード数 | 深さ | 評価値 | 読み筋 | 最善手 |
|---|---|---:|---:|---:|---:|---:|---:|---:|---:|
| C | 毎回初期化 | 48 | 517 | 48 | 48 | 31 | 46 | 45 | 17 |
| U | 毎回初期化 | 48 | 524 | 48 | 48 | 27 | 44 | 45 | 13 |
| C | 引き継ぐ | 586 | 6,498 | 586 | 586 | 375 | 574 | 580 | 301 |
| U | 引き継ぐ | 331 | 3,481 | 331 | 331 | 212 | 320 | 327 | 172 |

次に、毎回初期化して静的評価と同じ表を使って探索したときに、`MovePickerStage::Quiets` で並べ替えの対象となる静かな手が2手以上あった回数を調べた。
表の「同点あり」は最初の点数が同じ2手があった回数、「並びが変化」は候補の並びが変わる回数、「先頭が変化」は先頭の手が変わる回数を指す。
右の4列は、同じ候補の並びにある異なる2手の組を数えた。
最初の点数が同じ2手で、両方の表で増分に差が付き、その大小が逆になる場合を「逆転」とした。
増分まで同点になったり同点でなくなったりした結果、生成順まで含めた順位が入れ替わる場合も「順位変化」に含めた。
表のすべての列で並べ替えの時点に集計したため、その後の枝刈りなどで実際には読まれない手も含む。

| 静的評価 | 2手以上 | 同点あり | 並びが変化 | 先頭が変化 | 全組数 | 最初の点数が同じ組 | 逆転した組 | 順位変化のあった組 |
|---|---:|---:|---:|---:|---:|---:|---:|---:|
| C | 75,578 | 48,209 | 33,509 | 2,611 | 161,029,836 | 2,067,922 | 852,486 | 855,270 |
| U | 64,954 | 43,136 | 29,521 | 2,925 | 150,758,015 | 3,087,698 | 1,246,340 | 1,250,880 |

## 結論

同点の静かな手を比較するときの表だけを替えると、毎回初期化した延べ96手番のうち30手番で、探索を引き継いだ延べ917手番のうち473手番で、最善手が変わった。
最善手が変わった手番の内訳は、毎回初期化した場合はCで17手番、Uで13手番、探索を引き継いだ場合はCで301手番、Uで172手番だった。
探索を引き継いだ場合は、それまでに探索した手番で生じた違いも後の手番に影響する。
調べた対局数と手番の選び方も異なるので、この2つの割合の差から履歴を引き継ぐ効果を求めることはできない。

両方の表で同点の手の順序が変わり、2万ノードの探索に影響することを確認した。
最善手の変わる割合からは勝敗への影響は分からないため、棋力差を確かめるには、静的評価と同点の手の比較で使う表を別々に替えて対局する必要がある。
