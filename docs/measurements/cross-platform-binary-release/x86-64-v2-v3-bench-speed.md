# 基準命令セット別の配布ビルドのbench速度

## 目的

配布ビルドの`x86-64-v2`版と`x86-64-v3`版、および作業機の通常のビルド（`target-cpu=native`）の3つについて、固定局面を探索するコマンド`bench`を同じ条件で実行したときの1秒あたりの探索ノード数（以下NPS）を比べ、利用案内に書く配布ビルドの選び方の根拠にする。
採否の判定は行わない。

## コマンドライン

3つのビルドは、[設計書](../../plans/archived/cross-platform-binary-release.md)の配布ビルド規約と同じコマンドで、出力先のディレクトリ（`--target-dir`）だけを分けて作った。

```console
RUSTFLAGS="-C target-cpu=x86-64-v2 -C llvm-args=-inline-threshold=1000" cargo build --locked --release -p minase --bin minase --target x86_64-unknown-linux-gnu --target-dir target/dist-v2
RUSTFLAGS="-C target-cpu=x86-64-v3 -C llvm-args=-inline-threshold=1000" cargo build --locked --release -p minase --bin minase --target x86_64-unknown-linux-gnu --target-dir target/dist-v3
cargo build --locked --release -p minase --bin minase --target x86_64-unknown-linux-gnu --target-dir target/dist-native
```

3つ目は環境変数`RUSTFLAGS`を設定していないので、`.cargo/config.toml`の`-C target-cpu=native -C llvm-args=-inline-threshold=1000`が適用される。

測定では、3つのビルドを`v2`、`v3`、`native`の順に1回ずつ実行する組を3回繰り返した。
各回の実行には次のコマンドを使い、`<ビルド>`には`v2`、`v3`、`native`のいずれかを、`<ネット>`には[探索の測定に使う標準のネット](../../guides/evaluation-nnue.md#探索の測定に使う標準のネット)を指定した。

```console
printf 'setoption name RuleSet value lishogi\nsetoption name EvalFile value %s\nisready\nbench depth 12 repetitions 3\nquit\n' <ネット> \
  | taskset -c 12 target/dist-<ビルド>/x86_64-unknown-linux-gnu/release/minase --protocol usi
```

benchは乱数を使わないので、シードはない。

## 対象

3つのビルドはいずれもコミット`452b9040ecbb024941dc0030c91c709181dc5f2b`から作った。
コンパイラは`rustc 1.101.0 (4fe83d837 2026-12-22)`である。
評価ネットのSHA-256は`546d2085eeadd7bf54f4e2d3dbe777cdbf6e77698ce3187377b17a2cf3f483c7`、規則セットは`lishogi`、探索スレッド数は既定の1である。

## 環境

作業機`whitebase`で測った。
CPUはIntel Core Ultra 7 265KF（20コア20スレッド）で、カーネルはLinux 6.18.68-2-ltsである。
測定するプロセスは、最大周波数が最も高い性能コアである論理CPU 12に`taskset`で固定した。
測定が終わった時点のロードアベレージは12.77であり、同じ機械でほかの処理が動いていたが、棋力測定（`minase match run`と`minase spsa`）は動いていなかった。

## 結果

benchが出力する`median`行のNPS（3回の反復の中央値）は次のとおりであり、表の数値の単位はいずれもNPSである。
探索ノード数は、3つのビルドのすべての実行で411,850であり、探索結果はビルドによって変わらなかった。

| 組 | `x86-64-v2` | `x86-64-v3` | `native` |
|---|---|---|---|
| 1 | 900,722 | 917,916 | 914,211 |
| 2 | 897,206 | 917,619 | 915,615 |
| 3 | 900,833 | 917,314 | 917,046 |
| 中央値 | 900,722 | 917,619 | 915,615 |

9回の実行に、除外したものと異常終了したものはなく、全体の経過時間は約35秒であった。

3組の最大値と最小値の差（以下、幅）は、`x86-64-v2`が3,627（中央値の0.40%）、`x86-64-v3`が602（0.07%）、`native`が2,835（0.31%）であった。
`x86-64-v3`の中央値は`x86-64-v2`の中央値の1.019倍であり、その差（16,897）は、両者の幅のどちらよりも、また2つの幅の和よりも大きい。
`native`の中央値は`x86-64-v3`の中央値の0.998倍であり、その差（2,004）は`native`の幅より小さい。

## 結論

この機械では、`x86-64-v3`版は`x86-64-v2`版より約1.9%速く、作業機向けの`native`ビルドとの差は幅より小さいので、利用案内では、`x86-64-v3`が必要とする命令（AVX2やBMI2など）を備えるCPUに`x86-64-v3`版（配布名は`avx2`）を勧めつつ、`x86-64-v2`版（配布名は`sse42`）との差が小さいことを書く。
