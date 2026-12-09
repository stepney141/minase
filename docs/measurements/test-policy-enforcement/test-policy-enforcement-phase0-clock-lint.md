# 時計の読み取りと待機の直接の使用と、例外の一覧の形の試作（フェーズ0）

## 目的

[テストの方針を既定値と機械的な検査で強制する設計書](../../plans/archived/test-policy-enforcement.md)のフェーズ0の項目4として、Rustの静的検査の道具clippyのlint`disallowed_methods`で禁じる呼び出しの直接の使用を数え、clippyが`MonotonicClock::new`の経路を解決できるかを確かめ、例外の一覧の2つの形を3つの変異で比べて、採る形を決める。

## コマンドライン

測定は2026年12月9日に行った。
作業ブランチから`git worktree add --detach /tmp/minase-plans/b0-clock/tree test-policy-enforcement`で作った一時の作業ツリーのルートに、試作の[clippy.toml](test-policy-enforcement-phase0-clock-lint/clippy.toml)を置き、次の3つの構成で診断を集めた。

```console
cargo clippy -j 4 --workspace --all-targets --message-format=json
cargo clippy -j 4 -p minase --all-targets --features search-stats,tuning --message-format=json
cargo clippy -j 4 -p minase --all-targets --features embedded-pst-search --message-format=json
```

診断の位置と、それを含む関数の対応は、Python 3.13、`tree-sitter==0.25.2`、および`tree-sitter-rust==0.24.0`を使う[inventory.py](test-policy-enforcement-phase0-clock-lint/inventory.py)で求めた。
例外の一覧の試作では、実際の使用6か所に理由つきの`#[expect(clippy::disallowed_methods, reason = "…")]`を付けた状態（[baseline.patch](test-policy-enforcement-phase0-clock-lint/baseline.patch)）を作り、変異ごとの差分（同じディレクトリの`*.patch`）を当てて、[measure_exception.sh](test-policy-enforcement-phase0-clock-lint/measure_exception.sh)で通常のclippy、`--force-warn clippy::disallowed_methods`を加えたclippy、および2つの形の照合を順に実行した。
変異の間、一覧は書き換えていない。

## エンジン

測定の対象は、ブランチ`test-policy-enforcement`のコミット`9980d295`であり、この時点のmasterと同じである。
静的な検査だけで対局はしていないので、対局に使う規則の組（規則セット）は関係しない。

## 環境

測定に使った計算機は、作業機（Intel Core Ultra 7 265KF、20コア20スレッド）、rustc 1.100.0（`0ef1bc386` 2026-11-09）、clippy 0.1.100である。
ビルドは`CARGO_TARGET_DIR=/tmp/minase-plans/b0-clock/target`で行った。
測定の前に、進行中の棋力測定がないことを確かめた。

## 結果

### 禁止対象と追加候補

[clippy.toml](test-policy-enforcement-phase0-clock-lint/clippy.toml) は設計書の11経路を設定する。
最小対応版を指定する `msrv` は書かない。
crate 内だけに公開されたコンストラクターは `minase::search::clock::MonotonicClock::new` で解決できた。

追加候補のうち、`Instant::duration_since` は6か所（minase 4、minase-trainer 2）、`SystemTime::duration_since` は12か所（minase 7、minase-trainer 5）、`Instant::checked_duration_since` は0か所だった。
これらは追加設定を使った既定フィーチャのワークスペース Clippy で型を解決して数えた（[該当箇所](test-policy-enforcement-phase0-clock-lint/additional-typed.tsv)）。
`crossbeam`、`tokio`、`flume`、`async_std`、`parking_lot` の時限つき待機や受信は Rust のソースと依存関係に見つからなかった。
`recv_deadline`、`select_timeout`、`wait_deadline` もソースに見つからなかった。
`duration_since` などは、既に得た時刻の差を取る操作であり、その呼び出し自体は時刻を読まない。
これらは試作の禁止一覧に含めていない。

### 直接使用の一覧

[uses.tsv](test-policy-enforcement-phase0-clock-lint/uses.tsv) は、3構成の Clippy の `clippy::disallowed_methods` 診断を、crate、ファイル、ソース上の位置、操作で重複除去した一覧である。
1行に複数の診断がある場合は列で区別した。
クロージャの使用は外側の関数に、局所関数の使用はその局所関数に数えた。
`#[cfg(test)]` の内側、各 crate の `tests/`、テスト専用の補助をテスト側に含めた。
`uses.tsv`のフィーチャの欄は、既定で見えず追加構成で見えた使用だけを「限定」とする。
既定で有効な `native` の内側には使用があるが、追加した2構成だけで見つかる使用はなかった。

| crate | 本番の使用 | 本番の関数 | テストの使用 | テストの関数 |
|---|---:|---:|---:|---:|
| minase | 68 | 38 | 65 | 54 |
| minase-core | 0 | 0 | 0 | 0 |
| minase-trainer | 67 | 27 | 18 | 16 |
| 合計 | 135 | 65 | 83 | 70 |

| 操作 | minase 本番 | minase テスト | minase-trainer 本番 | minase-trainer テスト | 計 |
|---|---:|---:|---:|---:|---:|
| `Instant::now` | 26 | 17 | 37 | 15 | 95 |
| `Instant::elapsed` | 30 | 0 | 25 | 0 | 55 |
| `SystemTime::now` | 2 | 5 | 5 | 0 | 12 |
| `Receiver::recv_timeout` | 5 | 37 | 0 | 2 | 44 |
| `thread::park_timeout` | 1 | 1 | 0 | 0 | 2 |
| `Condvar::wait_timeout_while` | 0 | 0 | 0 | 1 | 1 |
| `MonotonicClock::new` | 4 | 5 | 0 | 0 | 9 |
| `thread::sleep`、`SystemTime::elapsed`、`Condvar::wait_timeout`、`Condvar::wait_timeout_ms`（各操作） | 0 | 0 | 0 | 0 | 0 |

禁止する呼び出しを直接含む本番の関数の数は、[点検](../../audits/test-policy-enforcement-2026-12-04.md)の見積もり（minase 35、minase-trainer 27、minase-core 0）に対して、今回はminase が38、minase-trainer が27、minase-core が0だった。
テストの側の使用は、点検の見積もりの78か所に対して83か所だった。
今回の一覧から `MonotonicClock::new` を除いて数え直すと minase の本番は35関数、全体のテストは78か所となる。
これは数値上の一致であり、点検と今回で対象とした呼び出しが個々に一致したことまでは示さない。
例えば、点検の `Instant::now` は minase-trainer で49か所だったが、今回の型による集計は52か所だった。

### 型解決と検出の実測

| 一時変更 | 確認結果 |
|---|---|
| 本番で `MonotonicClock::new()` を追加 | `-D clippy::disallowed_methods` で追加行にエラー |
| `#[test]` の関数で `MonotonicClock::new()` を追加 | 関数に `#[deny(clippy::disallowed_methods)]` を置き、ライブラリのテスト対象で追加行にエラー |
| `std::thread::sleep(Duration::ZERO)` | 追加行にエラー |
| `use std::thread::sleep as nap;` の後に `nap(...)` | import ではなく呼び出しの行にエラー |
| `let _f = std::thread::sleep;` と `true.then(Instant::now)` | 値の参照を置いた各行にエラー。`map` のクロージャ内の参照と呼び出しも検出 |
| `instant.elapsed()` | 追加行にエラー |
| `#[cfg(feature = "search-stats")]` と `#[cfg(feature = "embedded-pst-search")]` の各関数に `sleep` | 既定で診断なし。両フィーチャを有効にすると各行にエラー |
| `ManualClock` に `SearchClock::elapsed` を実装して `clock.elapsed()` を呼ぶ | 警告レベルの計測が終了コード0。呼び出しへの禁止の診断なし |
| 設定に存在しない `std::thread::b0_nonexistent_method` を追加 | `does not refer to a reachable function` は `-D warnings` でも警告、終了コード0 |

禁止対象の負例では終了コードだけを根拠にせず、追加行の `clippy::disallowed_methods` を確認した。
Clippy が出した経路の警告がエラーにならないので、`-D warnings` の成否だけでは設定の誤記を防げない。
本実装の検証では、経路ごとの診断、少なくとも自 crate 内の `MonotonicClock::new` に対する負例を残す理由になる。

### `#[expect]` の利用可能な範囲

| crate | manifest の `rust-version` | 現行 Clippy で1操作の `let` 文と1操作の関数を許可 |
|---|---|---|
| minase-core | 1.88 | 両方成功 |
| minase | 1.92 | 両方成功 |
| minase-trainer | 指定なし（edition 2024） | 両方成功 |

minase と minase-core は `[lints] workspace = true` を指定する。
ワークスペースでは Clippy の `all`、`cfg_not_test`、`ignore_without_reason` が `warn` である。
minase-trainer は同じ Clippy の設定を自前で指定し、Rust の `unsafe_op_in_unsafe_fn` と `missing_docs` を `warn` にする。

3種類の manifest を持つ小さな fixture で、両方の置き方が現行 Clippy の `-D warnings` で通った。
`rustc` 1.88、1.92、現行版の三つでも属性を含むソースのコンパイルに成功した。
古いツールチェーンの Clippy コンポーネントは未導入なので、古い版で実測したのは `rustc` による構文の受理までである。
現行 Clippy の `--force-warn clippy::disallowed_methods -D unfulfilled_lint_expectations` は、`#[expect]` の成立を保ったまま両方の呼び出しを診断した。

minase-core のライブラリルートに `#![forbid(clippy::disallowed_methods)]` を置いた状態で `cargo clippy -p minase-core --all-targets -- -D warnings` が終了コード0だった。
統合テストまでライブラリルートの `forbid` が伝わるという意味ではなく、同じコマンドが通常の lint で検査した統合テストにも該当箇所がなかった。

### 例外一覧の形を決める試作

実際の使用6か所に理由つき `#[expect]` を置いた（`search/clock.rs` の小さい関数2つ、`diagnostics/bench_mcts.rs` の `let` 文3つ、`diagnostics/perft.rs` の `let` 文1つ）。
[形1の一覧](test-policy-enforcement-phase0-clock-lint/shape1.json) と [検査](test-policy-enforcement-phase0-clock-lint/check_shape1.py) は、Rust の構文で見つけた例外の範囲に、`--force-warn` の型つき診断を重ね合わせる。
これにより、属性を許した関数内の、別名や関数値で参照した禁止操作も、操作ごとの件数として扱える。
[形2の一覧](test-policy-enforcement-phase0-clock-lint/shape2.json) と [検査](test-policy-enforcement-phase0-clock-lint/check_shape2.py) は、属性と直後の `let` 文または関数項目のソース文字列を、順序によらず重複も含めて照合する。
両方の検査で、理由のない許可、`allow`、内側属性、および `let` 文と関数以外に付けた例外は拒否する。
構文の走査には共通の [exception_source.py](test-policy-enforcement-phase0-clock-lint/exception_source.py) を使った。

表の通常 Clippy は、`-D unfulfilled_lint_expectations` を有効にし、既存の未移行箇所を警告のまま検査した。
全変異でコンパイル可能であることを終了コード0で確認した上で、一覧の照合による拒否を数えた。

| 変異・変更 | 通常 Clippy の禁止診断 | 形1の照合 | 形2の照合 |
|---|---|---|---|
| 基準の6例外 | 43件の既存警告 | 一致 | 一致 |
| (a) 属性を同じファイルの別の関数へ移す | 元の `new` に `Instant::now` の診断が1件増加 | 拒否。関数名が変化 | 拒否。直後の関数項目が変化 |
| (b) 許可済み `let` 文の初期化ブロックへ `sleep` を足す | 新たな警告なし | 拒否。`sleep` が1件増加 | 拒否。文の内容が変化 |
| (c) 未登録のモジュール全体に `#![allow(...)]` | 新たな警告なし | 拒否。局所 `expect` ではない | 同左 |
| (c) 未登録のモジュール全体に `#[expect(...)]` | 新たな警告なし | 拒否。属性の対象がモジュール | 同左 |
| 例外を含む `impl` を、関数を変えずにファイル内で移動 | 新たな警告なし | 一覧の更新不要 | 一覧の更新不要 |
| 移動後に `cargo fmt -p minase` を実行 | 新たな警告なし | 一覧の更新不要 | 2件の更新が必要。理由つき属性が複数行に改行 |
| 補足: 同じ属性と `let` 文を別の関数に移し、元の場所はその関数を呼ぶ | 新たな警告なし | 拒否。`run` から `b0_read_start` に変化 | 通過。文字列の組が移動前と同じ |

したがって、3変異を拒否できることを先に求め、次いで移動と整形が一覧の書き換えを要しない形を選ぶと、試作した中では形1になる。
形2をトークンで正規化すれば単純な改行の問題は避けられるが、同じ属性と文が別の関数へ移ることは、関数の所在を記録しない限り区別できない。

この試作の照合は minase のライブラリだけで行った。
本実装で形1を使うなら、検査が読む診断をその場で生成し、既定と追加の各構成から相対位置で重複除去する必要がある。
古い診断を別の版のソースに重ねる運用はしない。
また、試作のソース検査は `disallowed_methods` を名指しした属性を対象とする。
`allow(warnings)` など広い抑制やマクロ、異なる実装で同名の関数をどう識別するかは、この3変異の結果から安全とみなさない。

### テスト用の補助に集める箇所

- `recv_timeout` の39か所（minase 37、minase-trainer 2）は、値と切断を区別し、期限切れをテスト失敗にする受信補助へ集める。minase の子プロセスとの受信は、セッション補助に行の待機と診断を持たせる。プロトコル、探索および学習器のスレッド間通信でも、成功を時間切れに依存させない。
- 停止を `park_timeout` でポーリングする `worker_panics_cancel_other_workers_and_return_an_error` は、停止通知や同期点を使って待つ。`nn/pipeline.rs` の `wait_timeout_while` も、先行構築が進んだことを通知する仕組みに置き換えられるか検討する。期限は、どちらも停止しない誤りを失敗にする上限に限る。
- テストで `Instant::now` を使う32か所のうち、ログや疑似エンジンの基準時刻と、学習器ベンチの注入時計の初期値は、少数の基準時刻の補助に集め、経過時間を既知の `Duration` として進める。期限の前後を確かめるテストは、制御できる時計または既知の期限を入力し、実際に時間が過ぎることを待たない。学習器に探索の `SearchClock` を広げる必要はない。
- 一時領域の名前を得る `SystemTime::now` の5か所は、既存の一時領域補助に集め、プロセス ID と連番などで一意にする。時計を読む必要はない。

実時間の探索時計を手動時計に置き換える5か所は次のとおりである。

| ファイル（`crates/minase/src/search/` 以下） | 行 | 関数 |
|---|---:|---|
| `alphabeta/tests/handle.rs` | 179 | `search_apis_use_the_supplied_nnue` |
| `alphabeta/tests/history.rs` | 302 | `history_carry_survives_handle_round_trips_and_ages_once_per_go` |
| `alphabeta/tests/mod.rs` | 762 | `start` |
| `alphabeta/tests/mod.rs` | 1020 | `start_ponder` |
| `mcts/driver/tests.rs` | 2242 | `run_checks_tree_before_successful_return` |

## 結論

例外の一覧は、形1（相対パス、関数名、許した操作と回数の組）を採る。
2つの形はどちらも設計書の3つの変異を一覧を変えない限り拒否したので、設計書の決め方に従い、例外のある関数を変えずに行を動かす変更と整形で一覧の書き換えが要らないほうを選んだ。形2は`cargo fmt`による改行で2件の書き換えが要った。
clippyは、crateの中だけに公開された`minase::search::clock::MonotonicClock::new`の経路を解決し、一覧にない場所での呼び出しをエラーにした。
`clippy.toml`に書いた経路を解決できないときの診断は`-D warnings`でもエラーにならないので、フェーズ4では、禁止した経路のそれぞれが効くことを、禁止した呼び出しを足す変異で確かめる。
禁止する呼び出しを直接含む関数は、本番が65（`minase`が38、`minase-trainer`が27）、テストの側が70であり、テストの側は受信、待機、基準の時刻、および一時領域の名前の補助へ集めて減らす。
`minase-core`は使用が0件であり、ライブラリのルートを`forbid`にできる。
