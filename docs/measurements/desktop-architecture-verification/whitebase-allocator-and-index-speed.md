# エンジンの組み込み構成とアロケータ別の探索速度および5,000局分の対局索引JSONの処理時間

## 目的

[デスクトップアプリの技術構成の確定と事前検証の設計書](../../plans/archived/desktop-architecture-verification.md)の比較検証項目4および永続化方式の検討に基づき、単体エンジンを別実行ファイルとして同梱するsidecar方式の案Bと、グラフィカルユーザーインターフェース（以下GUI）本体の実行ファイルにエンジンをリンクして自身を子プロセスとして起動する内包方式の案Aにおける`native`有効と最小フィーチャおよび`mimalloc`とOS標準アロケータを組み合わせた4構成の計5構成で固定深さ探索の速度と探索結果の一致を比べ、あわせて5,000局規模の対局一覧索引を版番号つきJSON形式で保存、読込、絞り込み、および並び替えする所要時間の適否を判定する。

## コマンドライン

検証用ブランチの試作スクリプトを用い、5種類のエンジン構成と索引計測用の実行ファイルの計6本を、構成ごとに独立した一時ディレクトリを`CARGO_TARGET_DIR`に指定してクリーンビルドしたのち、単一の性能コア（論理CPU 12）へ固定し、実行順を巡回させながら3組測定した。

```console
compute python3 apps/desktop/scripts/measure_local.py \
  --build-whitebase-v3 \
  --rounds 3 \
  --cpu 12 \
  --net /path/to/546d2085eeadd7bf54f4e2d3dbe777cdbf6e77698ce3187377b17a2cf3f483c7.bin \
  --out whitebase-search-and-index.json
```

試作スクリプトは事前検証の完了時に撤去されるため、内部で実行した6本のビルドコマンドについて、再現に必要なフィーチャとフラグをすべて次に記載する。

```console
CARGO_TARGET_DIR=<tmp>/B RUSTFLAGS="-C target-cpu=x86-64-v3 -C llvm-args=-inline-threshold=1000" \
  cargo build --locked --release --target x86_64-unknown-linux-gnu --no-default-features --features native -p minase --bin minase
CARGO_TARGET_DIR=<tmp>/A-native-mimalloc RUSTFLAGS="-C target-cpu=x86-64-v3 -C llvm-args=-inline-threshold=1000" \
  cargo build --locked --release --target x86_64-unknown-linux-gnu --no-default-features --features mode-embedded-native,alloc-mimalloc --bin minase-desktop
CARGO_TARGET_DIR=<tmp>/A-native-std RUSTFLAGS="-C target-cpu=x86-64-v3 -C llvm-args=-inline-threshold=1000" \
  cargo build --locked --release --target x86_64-unknown-linux-gnu --no-default-features --features mode-embedded-native --bin minase-desktop
CARGO_TARGET_DIR=<tmp>/A-minimal-mimalloc RUSTFLAGS="-C target-cpu=x86-64-v3 -C llvm-args=-inline-threshold=1000" \
  cargo build --locked --release --target x86_64-unknown-linux-gnu --no-default-features --features mode-embedded-minimal,alloc-mimalloc --bin minase-desktop
CARGO_TARGET_DIR=<tmp>/A-minimal-std RUSTFLAGS="-C target-cpu=x86-64-v3 -C llvm-args=-inline-threshold=1000" \
  cargo build --locked --release --target x86_64-unknown-linux-gnu --no-default-features --features mode-embedded-minimal --bin minase-desktop
CARGO_TARGET_DIR=<tmp>/measure_index RUSTFLAGS="-C target-cpu=x86-64-v3 -C llvm-args=-inline-threshold=1000" \
  cargo build --locked --release --target x86_64-unknown-linux-gnu --no-default-features --features mode-sidecar --example measure_index
```

探索速度の測定では、エンジン通信規約であるUSI（Universal Shogi Interface）の診断コマンド`bench`を持たない最小フィーチャ構成の`A-minimal-*`も同じ条件で比較できるよう、標準入出力越しに`usi`、`setoption name RuleSet value JCSA`、`setoption name EvalFile value <標準評価ネット>`、`setoption name Threads value 1`、および置換表を16 MiBにする`setoption name USI_Hash value 16`を送って初期化した。
続いて`crates/minase/src/diagnostics/bench.rs`の`BENCH_POSITIONS`と同一の固定15局面それぞれについて、計測区間の外で`usinewgame`、`position sfen <局面> - 1`、および`readyok`の受信まで待つ`isready`を完了させてから、`go depth 12`の送信から`bestmove`の受信までの壁時計時間を`taskset -c 12`のもとで計測した。

索引処理の計測用実行ファイル`measure_index`は、決定的に生成した5,000局分の固定データを対象に保存、読込、絞り込み、および並び替えを実行する。
探索速度と索引処理のいずれの測定も乱数を使わないため、シードの指定はない。

## 対象

測定対象は、`master`のコミット`188ec3b3a11cad551df8787889a148fd8f72cef5`から分岐した検証用ブランチの試作コミット`3e4867422f0d84ab84435f0cac2f7b11ac193329`であり、エンジン本体の`crates/minase`と`crates/minase-core`は変更していない。
コンパイラは`rustc 1.101.0 (4fe83d837 2026-12-22)`であり、すべての構成でreleaseプロファイル（`lto = true`、`codegen-units = 1`）と同一の`RUSTFLAGS="-C target-cpu=x86-64-v3 -C llvm-args=-inline-threshold=1000"`を用いた。
評価ネットには[評価関数の手引き](../../guides/evaluation-nnue.md#探索の測定に使う標準のネット)が定める1,811,602バイトの標準評価ネット（SHA-256 `546d2085eeadd7bf54f4e2d3dbe777cdbf6e77698ce3187377b17a2cf3f483c7`）を指定した。
ビルドした6本の実行ファイルのフィーチャ構成、サイズ、およびSHA-256は次の表のとおりである。

| 構成名 | Cargoフィーチャ | アロケータ | 実行ファイルサイズ（バイト） | SHA-256 |
|---|---|---|---:|---|
| `B`（単体`minase`） | `minase/native` | `mimalloc` | 8,203,792 | `7f1a9fb50ba4ec7227e5fc71dac992d0faca6dc97147f612899cb2c8a32b5e66` |
| `A-native-mimalloc` | `mode-embedded-native,alloc-mimalloc` | `mimalloc` | 13,156,728 | `40dc7940b0b7a19e3614216088c8b5220446b6ad804b1d7947c8b78a6499047b` |
| `A-native-std` | `mode-embedded-native` | OS標準（glibc） | 12,806,440 | `fa9fb386a09849be03c1cf5daf66175443f49aab1fd88cff0b629b2097f34409` |
| `A-minimal-mimalloc` | `mode-embedded-minimal,alloc-mimalloc` | `mimalloc` | 12,122,568 | `b4cee81e6c1748591c3d09d565cd3480187ff5f61b848dd393385902cc078eef` |
| `A-minimal-std` | `mode-embedded-minimal` | OS標準（glibc） | 11,777,744 | `116d7b1836ed744b3974cca221512ebb6a7626c41c9ce8c4e1f149e67b8f8f60` |
| `measure_index` | `mode-sidecar` | OS標準（glibc） | 817,296 | `bd599932d84745ab5e7b023e793f89b44c111d386da8b1ee8d98cce47f7c7883` |

## 環境

2026年12月31日に作業機`whitebase`で測定した。
CPUはIntel Core Ultra 7 265KF（20コア20スレッド）、カーネルはLinux 6.18.68-2-ltsである。
測定プロセスは[配布ビルドの基準命令セット別のbench速度測定記録](../cross-platform-binary-release/x86-64-v2-v3-bench-speed.md)と同じく、最大周波数が最も高い性能コアである論理CPU 12に`taskset -c 12`で固定し、実行順の偏りを打ち消すため組ごとに先頭の構成を1つずつずらして3組計測した。
測定中、同一機械上で棋力測定（`minase match run`および`minase spsa`）や他のビルドは動いていなかった。
メモリ上限を`MemoryHigh=16 GiB`に制限するsystemdスライス`compute.slice`の使用量は、6本のクリーンビルド中に最大8.61 GiB（9,241,071,616バイト）となり、測定区間では1.64〜6.88 GiBで推移した。
1分間隔で採取した全10回の`compute.slice/memory.pressure`はすべて`some avg10=0.00 avg60=0.00 avg300=0.00`および`full avg10=0.00 avg60=0.00 avg300=0.00`であり、メモリ圧迫は発生しなかった。

## 結果

エンジン5構成の各3組（計15回、のべ225局面）すべてで、各局面の探索停止理由である`info string stop depth`、到達深さの`depth 12`、探索ノード数、評価値、および最善手が完全に一致し、15局面の合計探索ノード数はいずれの実行でも505,286ノードであった。
除外した実行および異常終了はいずれも0件であり、6本のクリーンビルドを含む全体の経過時間は522.5秒（うち探索15回と索引3回の計測実行は約10秒）であった。

15局面の合計探索時間と1秒あたりの探索ノード数（以下NPS）について、各組の実測値、中央値、および最大値から最小値を引いた幅を次の表に示す。

| 構成名 | 組1 時間（秒） / NPS | 組2 時間（秒） / NPS | 組3 時間（秒） / NPS | 時間中央値（幅、秒） | NPS中央値（幅） |
|---|---:|---:|---:|---:|---:|
| `B`（単体`minase`、`mimalloc`） | 0.642 / 787,046 | 0.623 / 811,593 | 0.640 / 789,140 | 0.640（0.019） | 789,140（24,547） |
| `A-native-mimalloc` | 0.633 / 798,732 | 0.621 / 813,978 | 0.623 / 811,698 | 0.623（0.012） | 811,698（15,247） |
| `A-native-std` | 0.656 / 770,738 | 0.650 / 777,856 | 0.649 / 778,823 | 0.650（0.007） | 777,856（8,085） |
| `A-minimal-mimalloc` | 0.627 / 805,776 | 0.649 / 778,042 | 0.639 / 791,132 | 0.639（0.022） | 791,132（27,734） |
| `A-minimal-std` | 0.643 / 785,778 | 0.659 / 767,208 | 0.640 / 790,005 | 0.643（0.019） | 785,778（22,797） |

同一の`mode-embedded-native`どうしでアロケータを比較すると、`mimalloc`有効版の中央値は811,698 NPSで、OS標準アロケータ版の777,856 NPSより33,842 NPS（4.35%）速く、その差は両者の幅の和である23,332 NPSを上回った。
一方、`mimalloc`を採用した`B`、`A-native-mimalloc`、および`A-minimal-mimalloc`の3構成の間では、中央値の差が最大22,558 NPSにとどまり、各構成における3組の幅（15,247〜27,734 NPS）の範囲に重なっているため、単体バイナリを同梱する案BとGUI本体へ内包する案Aの間に有意な探索速度の差はない。
なお、内部コマンド`bench`で置換表を保持したままプロセス内で計測した配布ビルドの速度測定では`lishogi`規則で約91.8万NPSであったのに対し、本測定の全体水準が約78万〜81万NPSとなっているのは、日本中将棋連盟規則（`JCSA`）のもとで15局面の1局面ごとにパイプ越しのUSIコマンド送受信を行う固定費が含まれるためである。

同じ測定の中で実行した5,000局分の対局一覧索引JSONの処理時間は次の表のとおりである。
直列化後のサイズは1,229,479バイトで、各項目にファイルパス、対局日時、先手名、後手名、`minase_core::Rules`が出力する正準順の規則オプション文字列、および対局結果を保持する。
保存では同一ディレクトリ内の一時ファイル書き出し、`sync_all()`によるディスク同期、およびアトミックな置換を行い、読込では全階層の重複JSONキー検査と正準規則文字列の完全一致検査を行う。
絞り込みと並び替えでは、日時範囲、対局者名、採用規則、および対局結果の複合条件で5,000件から333件を抽出し、指定したキーで整列する。

| 操作 | 組1（ミリ秒） | 組2（ミリ秒） | 組3（ミリ秒） | 中央値（ミリ秒） | 幅（ミリ秒） |
|---|---:|---:|---:|---:|---:|
| 5,000局索引の保存（`sync_all`およびアトミック置換込み） | 52.019 | 45.013 | 45.618 | 45.618 | 7.006 |
| 5,000局索引の読込（重複キー拒否および正準規則検査込み） | 6.507 | 6.328 | 6.478 | 6.478 | 0.179 |
| 5,000局からの複合条件絞り込み（333件一致）と並び替え | 0.128 | 0.121 | 0.134 | 0.128 | 0.013 |

5,000局の索引全体を起動時に読み込んで重複キーと正準規則の検査まで終える時間は中央値6.478ミリ秒、画面操作ごとの絞り込みと並び替えは中央値0.128ミリ秒（128マイクロ秒）に収まった。

## 結論

エンジン子プロセスにはOS標準アロケータより探索が速い`mimalloc`を用いるのが適切であり、既定で`mimalloc`を使う案Bと`mimalloc`を有効にした案Aの2構成の間で探索結果の一致と速度の同等性が確認できたうえ、5,000局規模の対局一覧索引も版番号つきJSONで読込6.5ミリ秒未満、絞り込みと並び替え0.13ミリ秒で完了するため、初期版にC言語ライブラリのビルドを伴うSQLiteを導入する必要はない。
