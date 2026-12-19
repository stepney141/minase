# direct-screlu-evaluation-diagnostics

## 目的

[旧系列の評価関数の比較](../../plans/archived/direct-screlu-evaluation.md)に先立ち、同じ局面での評価値の分布と、合法手を指したときの評価値の変化を3種類の重みと基準となる旧評価関数で比べる。

## コマンドライン

[旧版との照合](./direct-screlu-evaluation-compatibility.md)でビルドした学習器`minase-trainer`の診断機能を使った。
元のリポジトリから実行し、[集計用のスクリプト](./direct-screlu-evaluation-diagnostics/stats.py)で出力を照合した。
出力先に同名のファイルがない状態で実行する。

```console
work=$PWD/data/worktrees/direct-screlu-evaluation
trainer=$work/target/release/minase-trainer
dir=$PWD/data/direct-screlu-evaluation
base=crates/minase/nets/pst.bin
data=data/nnue-generation-iteration/diag-positions/human-1000/teacher.mnsd
gen3=/mnt/synology_nas/minase/nnue/nets/415020879b9086772acb168397dfa406a1432350c151f87b635b3f271153d1a9.bin
corrected=$dir/d7a1edb63e8acab062eb24cc52fb137a610ffc8a94243c7a75f42c89e13f5451.bin
v260=$dir/2a5925b289d966f57d7e85e2cc779d8c2d03fbc702eaaff33c7ece538442b27b.bin
taskset -c 19 "$trainer" diag nnue-distribution \
  --pair gen3 "$base" "$gen3" --pair corrected "$base" "$corrected" --pair v260 "$base" "$v260" \
  --data "$data" --sample 1000 --seed 20261213 --output "$dir/distribution.json"
taskset -c 19 "$trainer" diag nnue-moves --net "$gen3" --base "$base" \
  --positions "$data" --output "$dir/moves-gen3.json"
taskset -c 19 "$trainer" diag nnue-moves --net "$corrected" --base "$base" \
  --positions "$data" --output "$dir/moves-corrected.json"
taskset -c 19 "$trainer" diag nnue-moves --net "$v260" --base "$base" \
  --positions "$data" --output "$dir/moves-v260.json"
python3 -I "$work/docs/measurements/direct-screlu-evaluation/direct-screlu-evaluation-diagnostics/stats.py" "$dir"
```

旧系列の2候補で使えるのは整数の重みだけである。
次のコマンドでは、学習器が量子化前の重みとの比較に対応していないことを明示するかどうかも確かめた。

```console
"$trainer" diag nnue-removal --net "$corrected" --float "$dir/unavailable.npz" \
  --data "$data" --sample 10 --seed 20261213 --output "$dir/no.json"
```

## エンジン

コミット`e057548780ba86738fd1c25bcd67ab24b49b7430`でビルドした`minase-trainer`のSHA-256は`570089c624654f2a5c7ef84f806c4bbbec1c8e22342c3e1a18b32e1e61bd8b61`である。
[照合記録](./direct-screlu-evaluation-compatibility.md)と同じ第3世代、補正版、v2.6.0の重みを使った。
[学習後の診断の手引き](../../guides/nnue-training.md#学習した重みを診断する)に従い、基準には駒と升ごとの点数の表（PST）と駒の組合せの効果を表す因子分解機（FM）を併用する旧評価関数を使った。
基準のファイル全体のSHA-256は`efe2c1455f19c1b019051d672d37204e714ed1043daec88b44422c3a7f780c53`である。

既存の診断用データは、対局規則を`lishogi`とし、1手あたり100ノードで生成した967局を収めている。
入力ファイル全体のSHA-256は`17cc567a859ab6277c978f61e5a1d222b58c1a7a6b0117b7db8a44435c5d0e7f`である。
データの生成条件は`data/nnue-generation-iteration/diag-positions/human-1000/config.json`にある。

## 環境

2026年12月13日にIntel Core Ultra 7 265KFの作業機で、診断を1コアに制限して測定した。
物理20コア、論理20コア、メモリ30.9 GiBで、Rust 1.100.0とPython 3.14.10を使った。
同じ作業機で[旧30本の教師による対局診断](../../plans/nnue-halfkp-vm-gen3-evaluation.md)を同時に10局ずつ進め、テスト用のビルドも2コア以内で並行した。

## 結果

### 局面の評価値

967局に含まれる54,601局面から1,000局面を同じシードで抽出し、各局面で手番側から見た評価値を測った。
標本の添字列のSHA-256は`84c34afa2abaa1500ef6d8d7f97be61deb3c4866ff6ac51bbbe06c1f07f7fa6c`である。
次表では平均、標準偏差、絶対値の中央値をセンチポーンで示す。
傾きは基準の評価値を説明変数とする切片付きの単回帰で求めた。
相関係数はピアソンの相関係数である。

| 重み | 平均 | 標準偏差 | 絶対値の中央値 | 傾き | 相関係数 |
|---|---:|---:|---:|---:|---:|
| 基準 | −93.4 | 2,859.3 | 1,734.0 | 1.000 | 1.000 |
| 第3世代 | 61.9 | 1,987.6 | 1,228.0 | 0.674 | 0.969 |
| 補正版 | 36.9 | 3,068.5 | 1,967.5 | 1.052 | 0.980 |
| v2.6.0 | −23.2 | 2,880.6 | 1,764.0 | 0.995 | 0.988 |

### 合法手を指したときの評価差

967局それぞれの記録開始局面から合法手を列挙し、85,757手を調べた。
着手後の相手側から見た評価値の符号を反転し、着手前の手番側から見た評価値を引いたものを評価差とした。
各手に等しい重みを与え、局面内と局面間の両方のばらつきを含む標準偏差を求めた。
最後の列は各手で候補の評価差から基準の評価差を引いた値の絶対値を平均したもので、表の単位はすべてセンチポーンである。

| 重み | 評価差の平均 | 標準偏差 | 絶対値の平均 | 絶対値の最大 | 基準との平均絶対誤差 |
|---|---:|---:|---:|---:|---:|
| 基準 | 6.1 | 178.1 | 99.0 | 3,414 | 0.0 |
| 第3世代 | −30.7 | 87.3 | 53.9 | 2,600 | 89.8 |
| 補正版 | −48.7 | 138.5 | 80.2 | 3,377 | 97.0 |
| v2.6.0 | −36.5 | 135.9 | 71.3 | 3,326 | 84.0 |

分布の診断には1.06秒、合法手の診断には第3世代で2.18秒、補正版で1.89秒、v2.6.0で1.77秒かかった。
抽出した局面の除外、終局による着手の除外、合法手の不一致、診断中の異常はいずれも0件だった。

旧系列の重みを変換したファイルでは、先頭の4バイト`DSA1`が形式を示す。
分布を初めて診断したとき、重みのSHA-256を記録する処理がこの形式を識別できなかったため、`DSA1`の判定を追加した。
修正後に同じ入力で2回実行し、4つの出力ファイルがすべてバイト単位で一致した。

量子化前の重みとの比較を指定した場合は、量子化前のファイルを開く前に`Direct networks have no supported floating-point checkpoint`を出して終了コード1で終了し、報告ファイルを作らなかった。
整数の重みで駒を取り除いたときの評価差は[別の測定](./direct-screlu-evaluation-removal.md)に記録した。

## 結論

旧系列の2候補では第3世代より評価値と合法手の評価差のばらつきがともに大きく、枝刈りに同じ点数の基準を使ったときの影響も含めて対局で比較する。
