# エンジンを起動する統合テストの補助への移行の確認（フェーズ3）

## 目的

[テストの方針を既定値と機械的な検査で強制する設計書](../../plans/archived/test-policy-enforcement.md)のフェーズ3の完了の条件を確かめた結果を記録する。
フェーズ3では、統合テストがエンジン`minase`の実行ファイルを子プロセスとして起動する処理を、共有の補助`crates/minase/tests/common/engine.rs`にまとめた。
補助は、エンジンとGUIの通信プロトコル（将棋用のUSI、またはチェス系のCECP）で対話するセッションを始める関数と、コマンドラインのサブコマンドを実行する関数を分けて持つ。セッションを始める関数は、探索の準備の種類を必須の引数で受ける。種類は、準備しない、置換表（探索の結果を覚えておく表）1 MiBとテスト用の固定ネットで準備する、および準備の失敗を期待する、の3つである。エンジンの置換表の既定の容量は256 MiBであり、補助が1 MiBを指定するのは、テストが使うメモリを減らすためである。既定の容量を実際に確保することは、子プロセスを使わないテストで別に確かめる。
確かめるのは、補助の外で実行ファイルを起動するテストを検査が拒否すること、準備しない種類のセッションへ準備のコマンドを送ると失敗すること、準備で実際に既定の容量の置換表を作ることをテストが確かめていること、および書き換えの前後で実行されるテストが変わらないことである。
あわせて、書き換えの前後の最大メモリを比べる。

## コマンドライン

確認は2026年12月9日に行った。

```console
cargo fmt --all --check
cargo clippy --workspace --all-targets -- -D warnings
cargo nextest run -p minase
cargo nextest list -p minase
python3 scripts/ci/check_engine_launches.py
python3 scripts/ci/test_check_engine_launches.py
```

変異（検査の検出力を確かめるために一時的に入れる誤り）は、作業ブランチの変更を写した一時的な作業ツリーに1つずつ入れ、検査かテストを実行してから捨てた。

最大メモリは、[フェーズ0の記録](test-policy-enforcement-phase0-child-processes.md)と同じ方法で測った。既定のフィーチャでビルドした各テストの実行ファイルを、`--test-threads=1`を付けて直接起動し、実行ごとに`systemd-run --user --scope -p MemoryAccounting=yes`で新しいcgroupを作って、終了の直後に`memory.peak`を読んだ。この値は、子と孫のプロセス、ページキャッシュ、およびカーネルのメモリを含む。

## エンジン

対象は、ブランチ`test-policy-enforcement`の、フェーズ3の実装のコミットである。
評価関数は、テスト用の固定ネット`crates/minase/nets/test-layer-stack.bin`である。対局による測定はしていない。

## 環境

確認に使った計算機は作業機（Intel Core Ultra 7 265KF、20コア20スレッド）であり、コンパイラはrustc 1.100.0（`0ef1bc386` 2026-11-09）、cargo-nextestは0.9.152である。

## 結果

### 検査とテスト

`cargo fmt`、`cargo clippy`、および2つのPythonの検査は成功した。`cargo nextest run -p minase`は1,456件が成功し、失敗はなかった。一覧の1,458件との差の2件は、`#[ignore]`で通常の実行から外してあるテストである。
`cargo nextest list -p minase`が出すテストは、書き換えの前後とも1,458件であり、テストの実行ファイルの名前とテストの名前の組に、追加、削除、および改名はなかった。

### 準備の種類を変えたテスト

| ファイル | テスト | 変更 |
|---|---|---|
| `io_log.rs` | `logging_preserves_stdout_byte_for_byte` | ログの有無で標準出力が変わらないことを確かめるテストであり、探索をしないので、2つのセッションとも準備をやめた。標準出力のバイト単位の比較と、ログに記録した送信の全行の比較は残した。 |
| `io_log.rs` | `usi_session_records_handshake_search_and_exact_stdout` | セッションの置換表を256 MiBから1 MiBにした。ログに、`isready`より前に`USI_Hash`の値1を受信した記録があることも照合する。 |
| `debugging_tools.rs` | `bench_succeeds_as_a_usi_command` | セッションの置換表を256 MiBから1 MiBにした。`bench`が自分で確保する表は変えていない。 |
| `match_runner.rs` | `minase_cecp_match_is_failure_free_and_matches_usi` | 対局ハーネス`match run`が起動する候補のエンジンに、両方のプロトコルで`--candidate-hash 1`を渡した。 |

`rules_cli.rs`の`missing_ruleset_flushes_the_protocol_error_and_exits_one`と、`search_cli.rs`の`missing_mcts_model_ends_the_process_without_readyok`は、探索をしないが、準備が失敗することを確かめるテストなので、準備の失敗を期待する種類にして準備のコマンドを残した。

### 変異

| 変異 | 失敗した検査またはテスト |
|---|---|
| 補助の外の統合テストに、Cargoがテストへ渡す実行ファイルのパス`env!("CARGO_BIN_EXE_minase")`の参照を足す | `scripts/ci/check_engine_launches.py`が、足したファイルと行を挙げて終了コード1で終わった |
| 準備しない種類のUSIのセッションへ`isready`を送る | `io_log`の`logging_preserves_stdout_byte_for_byte`が、補助の`cannot send isready without preparation`で失敗した |
| `usi`への応答の宣言256は保ったまま、準備で確保する置換表の容量だけを1 MiBにする | `protocol::usi::tests::isready_allocates_the_default_transposition_table_before_the_first_go`が、容量1 MiBと期待値256 MiBの不一致で失敗した |
| 補助が送る`USI_Hash`の値を1から2にする | `io_log`の`usi_session_records_handshake_search_and_exact_stdout`が、記録した受信の行の不一致で失敗した |

4つ目は設計書の完了の条件にない変異であり、追加で確かめた。
3つ目のテストは、プロセスの中でプロトコルの処理を呼ぶ既存のテストであり、子プロセスも探索も足していない。

### 最大メモリ

| テストの実行ファイル | フェーズ0（MiB） | フェーズ3（MiB） | 差（MiB） |
|---|---:|---:|---:|
| `debugging_tools` | 919.6 | 664.6 | −255.0 |
| `io_log` | 471.4 | 218.3 | −253.1 |
| `lishogi_import` | 442.4 | 430.9 | −11.5 |
| `lishogi_validation` | 14.8 | 14.3 | −0.4 |
| `match_runner` | 498.9 | 243.4 | −255.5 |
| `rules_cli` | 12.0 | 10.6 | −1.5 |
| `search_cli` | 10.8 | 10.6 | −0.3 |
| `selfplay_generation` | 223.4 | 223.0 | −0.3 |
| `spsa_options` | 8.9 | 8.6 | −0.3 |

差の列は、丸める前のバイト数の差をMiBに直した値である。実行ファイルを起動するテストのファイルは10個あるが、`match_runner/network.rs`は`match_runner.rs`が取り込むモジュールなので、テストの実行ファイルは9個である。

## 結論

フェーズ3の完了の条件を満たした。エンジンを起動する10ファイルの統合テストは共有の補助を通り、補助の外で実行ファイルのパスを参照すると、継続的インテグレーション（CI）の検査が失敗する。
対話のセッションで256 MiBの置換表を確保していた3つの実行ファイルは、最大メモリがそれぞれ約255 MiB減った。`debugging_tools`に残る約665 MiBは、`bench`が自分で確保する256 MiBの表などによるものであり、設計書はこれを対象にしていない。
