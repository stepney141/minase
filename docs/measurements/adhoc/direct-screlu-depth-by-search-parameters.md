# direct-screlu-depth-by-search-parameters

## 目的

[同じ重みでも旧版v2.6.0より現行版の探索が浅かった](../direct-screlu-evaluation/direct-screlu-evaluation-compatibility.md)ため、現行版の探索係数だけを旧版の値に戻して深さがどう変わるかを調べる。

## コマンドライン

[測定スクリプト](./direct-screlu-depth-by-search-parameters/tune-depth.py)は、同じ実行ファイルを使って、現行の係数とv2.6.0の係数でそれぞれ12局面を探索する。
元のリポジトリから次のように実行した。

```console
work=$PWD/data/worktrees/direct-screlu-evaluation
dir=$PWD/data/direct-screlu-evaluation
out=$(mktemp -d)
(cd "$work" && taskset -c 19 cargo build --locked --release --offline --bin minase \
  -p minase --features tuning --target-dir "$out")
taskset -c 19 python3 -I "$work/docs/measurements/adhoc/direct-screlu-depth-by-search-parameters/tune-depth.py" \
  "$out/release/minase" \
  "$dir/2a5925b289d966f57d7e85e2cc779d8c2d03fbc702eaaff33c7ece538442b27b.bin" \
  "$dir/d7a1edb63e8acab062eb24cc52fb137a610ffc8a94243c7a75f42c89e13f5451.bin" \
  /mnt/synology_nas/minase/nnue/nets/415020879b9086772acb168397dfa406a1432350c151f87b635b3f271153d1a9.bin
```

## エンジン

`e057548780ba86738fd1c25bcd67ab24b49b7430`を、探索係数を起動後に変更できる機能`tuning`を有効にしてビルドした。
実行ファイルのSHA-256は`6ab70613af14b19616b0e7e33afb71d9fc096f1b0a2898dc9e7bcf16cdd2c7e7`である。
重みは[照合記録](../direct-screlu-evaluation/direct-screlu-evaluation-compatibility.md)と同じ3本で、ファイル名の拡張子を除いた部分がそれぞれのSHA-256である。
補正版はv2.6.0の後に対局結果に基づいて駒の位置の点数を直したものである。

現行の係数は`f4f03a344d6811dc07ab7960f8bb1f944767b31b`、旧版の係数は`bac8e2c9367107d47d8cb3c71ae6757044d0ddc8`のソースから得た。
両版とも104項目あり、名前と範囲はすべて一致した。
値の異なる100項目を[探索係数のオプション](../../guides/usi-extensions.md)で一括して切り替えた。
この100項目には、後のほうで読む手の深さをどれだけ減らすかを決める係数のほか、時間管理の係数なども含まれる。
探索局面数を最大40万ノードとしたので、持ち時間の配分は評価していない。

## 環境

2026年12月13日にIntel Core Ultra 7 265KFの作業機で、Rust 1.100.0とPython 3.14.10を使って測定した。
物理20コア、論理20コア、メモリ30.9 GiBで、同時に[旧30本の教師による対局診断](../../plans/nnue-halfkp-vm-gen3-evaluation.md)が10局ずつ進み、ビルドとテストも2コア以内で並行した。
測定は1コアに制限し、各探索を1スレッド、置換表256 MBで実行した。

## 結果

[2026年12月6日の調査](../../audits/gen3-network-against-v2-6-0-2026-12-06.md)と同じく、6局の70手目と200手目の後の計12局面で、規則を`L1,P0,P3,R1,E1,E2`に固定して各40万ノードを上限とした。
毎回プロセスを起動し直し、最後に報告した探索の深さを記録した。
次表には12局面の平均と標準偏差を手数で示し、標準偏差を括弧に入れた。
右端の列は、2組の係数で最善手が異なった局面の数である。

| 重み | 現行の係数 | 旧版の係数 | 最善手が変わった局面数 |
|---|---:|---:|---:|
| v2.6.0 | 18.17（1.46） | 21.17（2.15） | 4 |
| 補正版 | 18.08（0.64） | 20.00（1.35） | 7 |
| 第3世代 | 17.67（1.25） | 19.75（1.48） | 7 |

現行の係数では3本とも、`tuning`を無効にした[照合時の測定](../direct-screlu-evaluation/direct-screlu-evaluation-compatibility.md)と、各局面の深さおよび報告された探索局面数の合計が一致した。
重み3種類と係数2組の各組合せで12局面ずつ、計72回の探索に60.97秒かかり、除外と異常はともに0件だった。
v2.6.0の旧実行ファイルでの平均は20.42手だったため、同じ重みと旧版の係数を現行版で使うとこれを0.75手上回った。
ただし、どこまで枝刈りするかも変わるため、深さだけでは読みの正確さを比べられない。
実際、第3世代は旧版の係数で平均2.08手深く読んだが、[第3世代での係数調整後の長時間対局](nnue-gen3-search-retune-ltc.md)では現行の係数を使った側が得点率0.615で優位と判定された。

## 結論

v2.6.0に対する現行版の探索の深さの差は、探索係数を旧版に戻すだけで逆転したが、どちらの係数が強いかは同じ重みを使った対局で判定する必要がある。
