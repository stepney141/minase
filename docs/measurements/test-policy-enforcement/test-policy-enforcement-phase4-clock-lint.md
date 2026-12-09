# 時計の読み取りと待機の禁止と、例外の一覧の照合の確認（フェーズ4）

## 目的

[テストの方針を既定値と機械的な検査で強制する設計書](../../plans/archived/test-policy-enforcement.md)のフェーズ4の完了の条件を確かめた結果を記録する。
フェーズ4では、現在時刻を読む呼び出しと、決まった時間だけ待つ、または期限つきで待つ呼び出しを、Rustの静的検査の道具clippyの検査の規則（lint）`disallowed_methods`で、本番とテストの両方について禁じた。
実時間が要る場所は、その1操作だけを含む`let`文か小さい関数に、理由を書いた属性`#[expect(clippy::disallowed_methods, reason = "…")]`を付けて許し、例外の所在をコミットした一覧`scripts/ci/clock_exceptions.tsv`と照合する。照合のスクリプトは`scripts/ci/check_clock_exceptions.py`である。
確かめるのは、禁じた操作を足す変更と、例外の範囲を広げる変更が、clippyか一覧の照合で失敗すること、禁じていない呼び出しが失敗しないこと、および本番の挙動が変わっていないことである。
変異は、検査の検出力を確かめるために一時的に入れる誤りである。

## コマンドライン

確認は2026年12月9日に行った。

```console
cargo fmt --all --check
python scripts/ci/test_check_clock_exceptions.py
python scripts/ci/check_clock_exceptions.py
cargo nextest run --workspace
scripts/ci/run_feature_only_tests.sh
cargo nextest run -p minase --lib --features embedded-pst-search
scripts/ci/check_msrv.sh minase-core
scripts/ci/check_msrv.sh minase
```

`check_clock_exceptions.py`は、clippyを次の4つの構成で`-D warnings`を付けて実行する。続けて、同じ4つの構成で`--force-warn clippy::disallowed_methods`を付けて実行し、属性で抑えられた呼び出しも含めて、禁じた操作の呼び出しの位置を集める。集めた位置を、ソースの構文解析で求めた例外の属性の範囲と突き合わせ、一覧と比べる。

```console
cargo clippy --workspace --all-targets
cargo clippy --workspace --lib --bins
cargo clippy -p minase --all-targets --features search-stats,tuning
cargo clippy -p minase --all-targets --features embedded-pst-search
```

構文解析には、Pythonのパッケージtree-sitter 0.25.2とtree-sitter-rust 0.24.0を使った。clippyの診断が持つのは操作の名前とソースの位置だけであり、属性が掛かる範囲と、その範囲を含む関数の名前は、ソースの構文から求める必要があるからである。

変異は、作業ブランチの変更を写した一時的な作業ツリーに1つずつ入れ、検査を実行してから戻した。
探索結果の比較は、変更の前後のコミットを別々にreleaseビルドし、固定の局面を探索するコマンド`bench`の出力を比べた。条件と照合は、探索結果を変えないと申告したコミットの`bench`の出力を変更前と比べるCIの検査（`scripts/bench/check_bench_unchanged.py`、以下、親比較）と同じである。

## エンジン

対象は、ブランチ`test-policy-enforcement`のコミット`c8c13425`（禁止と例外）と`eef8058a`（一覧の照合）である。比較の基準は、その親の`9c7a6d0e`である。
評価関数は、テスト用の固定ネット`crates/minase/nets/test-layer-stack.bin`である。対局による測定はしていない。

## 環境

確認に使った計算機は作業機（Intel Core Ultra 7 265KF、20コア20スレッド）であり、コンパイラはrustc 1.100.0（`0ef1bc386` 2026-11-09）、clippyは0.1.100、cargo-nextestは0.9.152である。

## 結果

### 検査とテスト

`cargo fmt`、4つの構成のclippy、および照合のスクリプトのテスト9件は成功した。
`cargo nextest run --workspace`は2,144件、フィーチャ限定のテストは62件、`embedded-pst-search`のビルドのテストは1,159件が成功し、失敗はなかった。
宣言した最小対応版での検査（`check_msrv.sh`）は、`minase-core`（Rust 1.88）と`minase`（Rust 1.92）の両方で成功した。
比較の基準の`9c7a6d0e`と比べた、`cargo nextest list --workspace`のテストの名前の差は、受信の補助のテスト4件の追加だけであり、削除と改名はなかった。

### 禁じた操作と例外の件数

禁じた操作は、ルートの`clippy.toml`に挙げた11個の関数（標準ライブラリの10個と、エンジンの`MonotonicClock::new`）である。
例外は124件であり、一覧と一致した。1つの属性は1つの操作だけを許す。規則と合法手生成のライブラリ`minase-core`の例外は0件である。

| 操作 | `minase`の本番 | `minase`のテスト | `minase-trainer`の本番 | `minase-trainer`のテスト |
|---|---:|---:|---:|---:|
| `Instant::now` | 25 | 1 | 28 | 2 |
| `Instant::elapsed` | 24 | 0 | 25 | 0 |
| `SystemTime::now` | 2 | 0 | 5 | 0 |
| `Receiver::recv_timeout` | 5 | 1 | 0 | 1 |
| `thread::park_timeout` | 1 | 0 | 0 | 0 |
| `MonotonicClock::new` | 4 | 0 | 0 | 0 |
| 計 | 61 | 2 | 58 | 3 |

`thread::sleep`、`SystemTime::elapsed`、および`Condvar`の時限つきの待機3種の例外は、0件である。
テストの側の5件の内訳は、次のとおりである。`minase`では、補助のモジュール`test_util`の起点の取得（`instant_anchor`）と受信（`receive`）の2件である。`minase-trainer`では、補助のモジュール`test_support`の`instant_anchor`と`receive`の2件と、統合テスト`tests/spill.rs`の`instant_anchor`の1件である。

### テストの変更

期限つきの受信は、crateごとの補助`receive`に集めた。補助は値か切断を返し、期限が切れるとテストを失敗させる。
補助のテストは、値と切断を、送信側を捨てたチャネルで区別し、期限切れを、送信側を保ったままの空のチャネルと期限0で確かめる。実時間は待たない。
実時間の探索の時計を渡していた次の5か所は、テストが時刻を進める時計に替えた。

| `crates/minase/src/search/`からの相対パス | 関数 |
|---|---|
| `alphabeta/tests/handle.rs` | `search_apis_use_the_supplied_nnue` |
| `alphabeta/tests/history.rs` | `history_carry_survives_handle_round_trips_and_ages_once_per_go` |
| `alphabeta/tests/mod.rs` | `start`（テストの補助） |
| `alphabeta/tests/mod.rs` | `start_ponder`（テストの補助） |
| `mcts/driver/tests.rs` | `run_checks_tree_before_successful_return` |

### 変異

| 変異 | 失敗した検査 |
|---|---|
| 一覧にない場所で`sleep`を直接呼ぶ | clippyの`disallowed_methods`が`std::thread::sleep`を拒否した |
| 別名でimportして呼ぶ、および関数を値として渡す | clippyの同じlintが、別名`nap`の先の`std::thread::sleep`と、値として渡した`std::time::Instant::now`を拒否した |
| `Instant::elapsed`を呼ぶ | clippyの同じlintが拒否した |
| 一覧にない場所で`MonotonicClock::new`を呼ぶ | clippyの同じlintが`minase::search::clock::MonotonicClock::new`を拒否した |
| フィーチャ限定のコードで呼ぶ | 既定の構成のclippyは成功し、`search-stats,tuning`の構成が`sleep`を、`embedded-pst-search`の構成が`park_timeout`を拒否した |
| 許可済みの`let`文へ`sleep`を足す | clippyは成功し、一覧の照合が、1つの属性の範囲に操作が2件あることと、その関数の`sleep`が1件増えたことを報告した |
| 属性と`let`文を同じファイルの別の関数へ移す | clippyは成功し、一覧の照合が、元の関数の`Instant::now`が1件減り、移した先の関数で1件増えたことを報告した |
| 一覧にないモジュール全体を許す | clippyは成功し、一覧の照合が、例外の範囲が`let`文でも関数でもないことを報告した |

テストが時刻を進める時計の`elapsed`と、受信の補助`receive`の呼び出しだけを足した変更では、clippyは成功した。
標準ライブラリの10個の関数のそれぞれを呼ぶ変更も入れ、10個のすべてをclippyが拒否することを確かめた。
どの変異も、コンパイルの失敗ではなく、lintか照合で失敗した。

### 本番のコードの差分と探索結果

本番のコードの差分は、理由つきの属性の追加、禁じた1操作だけを取り出す局所変数か小さい関数への切り出し、`minase-core`のライブラリのルート（`src/lib.rs`）で同じlintを例外なしに禁じる`#![forbid(clippy::disallowed_methods)]`、およびフィーチャ`test-util`で公開するテストの補助のモジュールの宣言だけである。時刻を読む条件、待つ期限、受信の後の分岐、および探索の判定は変えていない。
フィーチャを指定しないreleaseビルドの`bench`の出力は、αβ探索の深さ16と、PV-MCTS（方策と価値のネットを使う木探索）の3つの条件のすべてで、変更の前と一致した。

## 結論

フェーズ4の完了の条件のうち、手元で確かめられるものを満たした。8つの変異はclippyか一覧の照合で失敗し、禁じていない呼び出しは失敗せず、一覧と実際の例外の差は空であり、`minase-core`の例外は0件である。
CIでの親比較の一致と、変更の後の`rust`ジョブの所要時間は、設計書の「状態」節に書く。
