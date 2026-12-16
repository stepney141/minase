# 固定15局面で使った規則の訂正と対局用の探索との照合

## 目的

[旧実装との照合](../direct-screlu-evaluation/direct-screlu-evaluation-compatibility.md)、[探索速度](direct-screlu-throughput.md)、[処理別の所要時間](direct-screlu-search-profile.md)の記録で、[固定局面を探索するコマンド`bench`](../../../crates/minase/src/diagnostics/bench.rs)が使った規則を`lishogi`と記したのは誤りである。
これらの測定では[対局用の規則を指定するオプション](../../guides/usi-extensions.md)の`RuleSet`を`lishogi`に設定したが、`bench`はその指定にかかわらず日本中将棋連盟の規則セット`JCSA`を使う。
上記3件のうち`bench`を使った結果は`JCSA`での測定として扱う。

そこで、同じ15局面を2通りの規則で探索し、指し手や探索局面数がどれだけ変わるかを確かめた。
通常の対局で探索を指示する`go`コマンドが規則の指定に従うことも、各局面を個別に探索して確かめた。

## コマンドライン

[照合用のスクリプト](direct-screlu-bench-rules/verify.py)では、直接出力に対応したコミット`e0575487`のminaseを通常版と呼び、その`bench`を`RuleSet`の設定だけ変えて2回実行した。
`lishogi`で同じ固定局面を調べるため、一時ディレクトリで通常版の`bench`内部の規則を指定する1行だけを`lishogi`に替えた。
通常版で同じ局面を1つずつ指定して`go depth`を実行し、`JCSA`なら通常版、`lishogi`なら規則を替えた版の`bench`と比較した。
各探索で深さ、探索局面数、最善手、評価値が一致するかを検証した。
このほか、直接出力に対応する変更の前後でも`bench`の結果を比較した。

次のコマンドは、主作業ツリーに各重みと実行ファイルのキャッシュがある状態で実行する。
深さ5での動作確認の後、重みごとに元の測定と同じ深さで探索し、[局面ごとの結果](direct-screlu-bench-rules/comparison.jsonl)と照合する。

```bash
set -euo pipefail
d=$(mktemp -d)
src=$PWD/data/worktrees/direct-screlu-search-coefficients/docs/measurements/adhoc/direct-screlu-bench-rules
rev=e057548780ba86738fd1c25bcd67ab24b49b7430
engine="$PWD"/target/match-cache/$rev/minase
build="$d"/source
file=crates/minase/src/diagnostics/bench.rs
mkdir "$build"
git archive "$rev" .cargo Cargo.toml Cargo.lock crates |tar -xf - -C "$build"
(
    cd "$build"
    test "$(grep -c 'let rules = Rules::JCSA;' "$file")" = 1
    sed -i 's/let rules = Rules::JCSA;/let rules = Rules::LISHOGI;/' "$file"
    CARGO_BUILD_JOBS=1 taskset -c 19 cargo build --release --locked --offline -p minase --bin minase
)
sed 's/let rules = Rules::LISHOGI;/let rules = Rules::JCSA;/' "$build/$file" | cmp - <(git show "$rev:$file")
sha256sum "$engine" "$build/target/release/minase"
before=target/match-cache/f4f03a344d6811dc07ab7960f8bb1f944767b31b/minase
simple=/mnt/synology_nas/minase/nnue/nets/d0d1bf33fa7aef3faa40fb0696872eb632a959313d9b03a6df216d99b4f5441d.bin
gen3=/mnt/synology_nas/minase/nnue/nets/415020879b9086772acb168397dfa406a1432350c151f87b635b3f271153d1a9.bin
v260=/home/stepney141/board-games/minase/data/direct-screlu-evaluation/2a5925b289d966f57d7e85e2cc779d8c2d03fbc702eaaff33c7ece538442b27b.bin
corrected=/home/stepney141/board-games/minase/data/direct-screlu-evaluation/d7a1edb63e8acab062eb24cc52fb137a610ffc8a94243c7a75f42c89e13f5451.bin
cfg=("$build/$file" "$engine" "$build/target/release/minase" "$before" "$simple" "$gen3" "$v260" "$corrected")
sha256sum "$before" "$simple" "$gen3" "$v260" "$corrected"
taskset -c 19 python3 -I "$src"/verify.py "${cfg[@]}" "$d"/small.jsonl 5
taskset -c 19 python3 -I "$src"/verify.py "${cfg[@]}" "$d"/comparison.jsonl
cmp "$src"/comparison.jsonl "$d"/comparison.jsonl
python3 -I - "$d/comparison.jsonl" <<'PY'
from pathlib import Path
import json,sys
for line in Path(sys.argv[1]).read_text().splitlines():
    row=json.loads(line)
    a,b=row["JCSA"],row["lishogi"]
    changes=[sum(a[k][i]!=b[k][i] for k in a) for i in (1,2,3)]
    print(row["network"][:8],row["depth"],*changes)
    for rules in ("JCSA","lishogi"):
        values=row[rules]
        print(rules,sum(x[1] for x in values.values()),values["game-4-ply-246"][1])
PY
```

## エンジン

通常版はコミット`e057548780ba86738fd1c25bcd67ab24b49b7430`のminaseである。
[直接出力に対応する変更](../../adr/select-the-nnue-head-on-load-and-allow-direct-screlu-for-inference.md)の前後を、第3世代では深さ12と15、Simpleでは深さ12で比べた。
この変更前のコミットは`f4f03a344d6811dc07ab7960f8bb1f944767b31b`である。

| 実行ファイル | SHA-256 |
| --- | --- |
| 変更前 | `ad48f4eb51a1841a64bc01f95f51ad578017bd256104789ced90f35027156daf` |
| 通常版 | `7c96519496e3dcb0e87c269a28eed76d7557aac361a9f237085c9eae6373f24d` |
| 通常版で`bench`の規則だけを替えた版 | `5fe8f6f71549713b5ed758c3256f1cd578c9f5ef3719340551637be024989b8f` |

変更前から使える評価関数の構造はSimpleとLayerStackである。
第3世代はLayerStackを使う重みで、今回の比較を始めた時点の標準だった。
表のv2.6.0は同名の公開版で使った重み、補正版はその後に[別の初期値から学び直して序中盤の点数を補正した重み](direct-screlu-correction-and-piece-removal.md)を指す。
各ファイルのSHA-256はコマンド中の重みのファイル名から拡張子を除いた値である。

## 環境

2026年12月14日にIntel Core Ultra 7 265KF（物理20コア、論理20コア）の論理コア19で実行した。
探索ワーカーは1つ、置換表は256 MiBとした。
別の診断と並行したため、ここでは速度を比較しない。
`go depth`では探索ごとに`usinewgame`で初期化し、`position sfen`に盤面と手番を与えた。
局面に至るまでの指し手は指定していないので、千日手の判定に使う履歴はその局面から始まる。
毎回`state`の応答で規則、盤面、手番を照合し、対局が継続中であることも確認した。

## 結果

8条件の各15局面、計120件すべてで、通常版の`bench`は`RuleSet`の指定によらず同じ結果を返した。
また、`go depth`で両規則をそれぞれ120件ずつ調べた計240件は、すべてその規則を内部で使う`bench`と一致した。
第3世代の深さ12と15、Simpleの深さ12で調べた45件は、変更前と通常版の`bench`で一致した。
通常版の探索局面数の合計は、冒頭の3記録と全8条件で一致した。

表の右3列は、`JCSA`と`lishogi`でそれぞれの項目が異なった局面の数である。
同じ局面で複数の項目が異なれば、該当する各列に数えた。
同じ15局面で重みと深さを替えたため、各行を独立な標本とはみなせない。

| 重み | 深さ | `JCSA`の探索局面数 | `lishogi`の探索局面数 | 局面数が異なる | 最善手が異なる | 評価値が異なる |
| --- | ---: | ---: | ---: | ---: | ---: | ---: |
| Simple | 12 | 921,830 | 921,297 | 7 | 2 | 5 |
| 第3世代 | 12 | 572,686 | 537,064 | 7 | 2 | 5 |
| 第3世代 | 15 | 2,108,679 | 2,053,688 | 9 | 1 | 8 |
| v2.6.0 | 15 | 2,885,353 | 2,454,483 | 9 | 2 | 8 |
| 補正版 | 15 | 5,302,094 | 5,404,358 | 8 | 2 | 5 |
| 第3世代 | 16 | 3,005,860 | 2,839,713 | 10 | 3 | 8 |
| v2.6.0 | 16 | 4,175,305 | 3,725,671 | 9 | 4 | 8 |
| 補正版 | 16 | 9,869,090 | 10,102,758 | 8 | 1 | 5 |

各行を足し合わせると、最善手は延べ120件中17件で異なった。
[処理別の所要時間の測定](direct-screlu-search-profile.md)で補正版の探索局面数が最も多かった第4局246手目（`game-4-ply-246`）は、深さ16でどちらの規則でも6,957,006局面を調べた。
この1局面が全体に占める比率は`JCSA`で70.49%、`lishogi`で68.86%だった。
局面ごとの結果を収めた[`comparison.jsonl`](direct-screlu-bench-rules/comparison.jsonl)のSHA-256は`3cb5fb9bf5e5a907edb71b1e984c03d92a208e47664f872e1a5fb3eeee4a73b9`である。

## 結論

通常版の`bench`は`JCSA`で固定されているため、`RuleSet`に`lishogi`を指定しても、`lishogi`で指した対局とは規則がそろわない。
補正版で1局面に探索が集中する傾向は`lishogi`でも見られたが、全体の探索局面数や個々の最善手は規則により異なった。
[補正版の棋力判定に用いた対局](../direct-screlu-evaluation/direct-screlu-evaluation-corrected-ltc.md)は`go`を用いて`lishogi`で指したもので、この訂正によって勝敗や判定は変わらない。
