# 測定、学習、およびデータに関わる9項目の修正の検証（フェーズ2）

## 目的

[テストの棚卸し監査が見つけた契約違反を修正する設計書](../../plans/archived/test-audit-contract-fixes.md)のフェーズ2（項目C02からC10）の修正版を、着手時点の主ブランチ`master`と比べ、回帰テストが修正の有無を見分けること、マージ前の検査一式が通ること、および固定の局面を探索するコマンド`bench`の探索結果が一致することによって、フェーズ2の完了の条件を満たすかを判定する。

本記録では、設計書に従い、テストの中で期待値と実際の値を比べる文を**検証文**、テストの検出力を確かめるために本番コードへ一時的に入れる誤りを**変異**と呼ぶ。

作業は、設計書が定める2つの役割で分担した。
コードの実装は、主エージェントから実装を任された実装役のエージェントが行い、検証は、利用者と対話して作業の全体を進める主エージェントが行った。

## コマンドライン

検証日は2026年12月28日（日本標準時）である。
特に断らない限り、コマンドはリポジトリの作業ツリー`data/worktrees/test-audit-contract-fixes`のルートで実行した。
単体テストと`bench`の照合は固定の入力と差し替えた外部境界だけを使うため、乱数のシードの指定はない。

変異の確認は、作業ツリーとは別の場所（`/tmp/tacf-mut`）に候補と同じ内容の複製を作り、変異を1つずつ入れて次のテストを実行し、元へ戻す手順で行った。
Rustのビルドとテストを伴うコマンドは、メモリの上限をかけるラッパーコマンド`compute`のもとで実行した。

```console
compute cargo nextest run -p minase stats match_runner harness::limit zero_selfplay
compute cargo nextest run -p minase-trainer nnue::train
python3 scripts/lishogi/test_fetch_lishogi_games.py
python3 scripts/loop/test_loop_phase6.py
(cd tools/train/zero && OMP_NUM_THREADS=1 MKL_NUM_THREADS=1 python -m unittest tests.test_runner)
```

最後の行の`python`は、`tools/train/zero`の仮想環境のPythonである。

次に、[テスト運用の手引き](../../guides/testing-operations.md)が定める標準のマージ前の検査18コマンドと、文書の検査2コマンドを実行した。

```console
cargo fmt --all --check
~/.cache/minase-clock-lint/bin/python scripts/ci/check_clock_exceptions.py
cargo nextest run --workspace
scripts/ci/run_feature_only_tests.sh
RUSTDOCFLAGS="-D warnings" cargo doc --no-deps -p minase-core
RUSTDOCFLAGS="-D warnings" cargo doc --no-deps -p minase
RUSTDOCFLAGS="-D warnings" cargo doc --no-deps -p minase --lib --no-default-features
RUSTDOCFLAGS="-D warnings" cargo doc --no-deps -p minase --lib --no-default-features --features embedded-pst-search
RUSTDOCFLAGS="-D warnings" cargo doc --no-deps -p minase --features embedded-pst-search,search-stats
cargo test --workspace --doc
cargo test --doc -p minase --no-default-features
cargo test --doc -p minase --no-default-features --features embedded-pst-search
cargo test --doc -p minase --features embedded-pst-search,search-stats
scripts/ci/check_msrv.sh minase-core
scripts/ci/check_msrv.sh minase
python3 scripts/ci/check_workflow_tests.py
python3 scripts/ci/check_engine_launches.py
python3 scripts/ci/check_cfg_test.py
python3 scripts/ci/check_doc_links.py
python3 scripts/ci/check_research_archive.py
```

続けて、変更したファイルに対して同手引きが求めるPythonのテストを実行した。
`scripts/lishogi/`と`scripts/loop/`のテストは、作業機のPython 3.14.10とPython 3.11.15の両方で実行した。

```console
for py in python3 /home/stepney141/.local/share/uv/python/cpython-3.11-linux-x86_64-gnu/bin/python3.11; do
  "$py" scripts/lishogi/test_fetch_lishogi_games.py
  "$py" scripts/loop/test_loop_phase1.py
  "$py" scripts/loop/test_loop_phase2.py
  "$py" scripts/loop/test_loop_phase3.py
  "$py" scripts/loop/test_loop_phase5.py
  "$py" scripts/loop/test_loop_phase6.py
  "$py" scripts/loop/test_loop_phase7b.py
done
```

`tools/train/zero`のテストは、候補のコミットを取り出した複製を対象に、[開発用のコンテナ](../../guides/dev-container.md)の中で実行した。
コンテナには、起動の前にメモリとスワップの合計の上限12 GiBを設定した。

```console
docker exec -e OMP_NUM_THREADS=1 -e MKL_NUM_THREADS=1 minase-tacf-main-dev-1 bash -c \
  'source /opt/minase-zero/env.sh && (cd tools/train/zero && uv run --frozen python -m tests.strict_run)'
```

最後に、コミットの件名の種別に応じて照合を省く処理を使わない指定（`--direct`）を付けて、基準と候補の2つのコミットの間で`bench`の探索結果を直接照合し、あわせてテストを除く本番コードの差分を読んだ。

```console
python3 scripts/bench/check_bench_unchanged.py --direct \
  2f1e4ff535e875fc83cfe9a761e04f2023498e7d \
  c9f870b8059ebfdaf2be535f6f0fdb2f5307afbb
git diff 2f1e4ff535e875fc83cfe9a761e04f2023498e7d..c9f870b8059ebfdaf2be535f6f0fdb2f5307afbb -- crates scripts tools
```

## 対象

比較の基準は、フェーズ2の着手時点の`master`の先端のコミット`2f1e4ff535e875fc83cfe9a761e04f2023498e7d`である。
マージする候補は、ブランチ`test-audit-contract-fixes`のコミット`c9f870b8059ebfdaf2be535f6f0fdb2f5307afbb`であり、基準の上に次の6つのコミットを積んでいる。
ブランチにはこの後に、本記録の追加と、設計書および開発ロードマップの状態の更新だけを行う`docs`のコミットを積む。

| コミット | 項目 | 本番コードの変更 |
|---|---|---|
| `e862770d` | C02、C03 | `crates/minase/src/stats.rs`に、検査つきの型`GsprtHypotheses`を足した。構築のときに、2つの値が有限であること、絶対値が600 Elo以下であること、および期待得点に変換した値でH0がH1より小さいことを検査する。対数尤度比を計算する公開の関数、`minase match run`の引数の解析、保存済みの実行条件の復元、および集計がこの型を使う。保存済みの実行条件の欄の名前は変えていない。`crates/minase/src/harness/limit.rs`の公開の型`TimeControl`の3つの欄を`u64`から`u32`に変え、引数の解析と保存済みの条件の復元が`u32`に収まらない値を拒否するようにした。この2つは公開の関数の引数と公開の欄の型を変えるので、コミットに互換性を壊す変更の印を付けた。 |
| `d2f1ace9` | C04 | `crates/minase-trainer/src/nnue/train/record.rs`の`reconcile_log`が、検証で重みを選ぶ設定（`--validation-patience`の指定）のときに検証の間隔を受け取り、番号が間隔の倍数に当たる確定済みの行に検証損失がなければ拒否する。 |
| `d662ccf3` | C09 | `crates/minase/src/bin/minase/zero_selfplay/output.rs`の、確定する範囲を決める処理と全体を合計する処理が、保存済みの値から合算する21個の計数を桁あふれの検査つきで加算し、桁あふれを欄の名前つきのエラーとして返す。 |
| `0ea4f2dc` | C05、C06 | `scripts/lishogi/fetch_lishogi_games.py`が、一時的な通信の失敗の再試行の回数を要求ごとに数え、ランキングとチームの取得で`TimeoutError`を捕捉して失敗を記録する。 |
| `2293480b` | C07 | `scripts/loop/retrospective.py`が、対照との得点の差について保存済みの3種の信頼区間（両方が有効なペアの区間、片側だけ破棄されたペアを負けと仮定した区間、および勝ちと仮定した区間）を名前つきで出力する。現在のコードが作らない古い欄の名前を読む分岐を除いた。 |
| `c9f870b8` | C08、C10 | `tools/train/zero/minase_zero/runner.py`が、生成器の起動に最初に成功した時点のスレッド数とGPUの数を、生成の設定と同じディレクトリのファイル`launch.json`に保存し、サイクルの記録へ読み戻す。既存の生成のジョブへ合流するときに、手元と借用機（時間単位で借りる計算機）の両方にある設定のファイルと確定済みの塊（教師の局面を分けて書き出す単位）を、検査和の照合へ1回だけ渡す。 |

項目C08の方式は、設計書の決定1について利用者が2026年12月28日に選んだ選択肢(1)、つまり生成器を最初に起動した時点の構成を保存してサイクルの記録へ読み戻す方式に従う。
`launch.json`は、生成器の起動が最初に成功した直後に、1回だけ書く。
起動の呼び出しが失敗した機械の構成を残さないためである。
`launch.json`がないのに生成器が書く設定のファイルが既にある場合と、`launch.json`の内容が不正な場合は、既定値で補わずにエラーにする。
そのため、本修正より前のコードで生成を始めて完了していないサイクルは、修正後のコードでは再開できない。

## 環境

検証は作業機`whitebase`で実行した。
CPUは1ソケット、物理20コア、論理20コアのIntel Core Ultra 7 265KFであり、物理メモリは約30 GiB、スワップ領域は約35 GiBである。

Rustのツールチェーンには`rustc 1.101.0`とテストランナー`cargo-nextest 0.9.152`を用いた。
最小対応Rust版の検査では、`minase-core`に`rustc 1.88.0`、`minase`に`rustc 1.92.0`を用いた。
Pythonの処理系には、作業機の既定であるPython 3.14.10と、継続的インテグレーションの実行環境に揃えたPython 3.11.15を用いた。

検証の実行中、同じ計算機で並行して動いていた棋力測定や係数調整はなかった。
`bench`の照合と開発用のコンテナの中のテストは、フェーズ3の実装役のエージェントがテストを実行している間に走らせた。
どちらも結果が負荷に依存しない検査であり、所要時間だけが影響を受ける。

## 結果

### 項目ごとの判定と、修正前の失敗の観測

9項目の結果は、すべて「修正した」である。
実装役は、項目ごとに回帰テストを先に書き、本番コードを直す前に実行して、次の表の失敗を検証文の不一致として観測した。
C09の観測では、テストのビルドの桁あふれの検査を切り（`CARGO_PROFILE_TEST_OVERFLOW_CHECKS=false`）、算術のパニックではなく、折り返した値がそのまま受理されることを観測した。

| 項目 | 回帰テスト | 修正前に観測した失敗 |
|---|---|---|
| C02 | `gsprt_cli_rejects_601_elo`ほか3件 | 601 Eloの仮説の拒否を期待したが、引数の解析と実行条件の構築が受理した。 |
| C03 | `time_limit_rejects_u64_max_increment`ほか2件 | `u64`の最大値の加算の拒否を期待したが、時間制御が構築された。 |
| C04 | `resume_rejects_missing_scheduled_validation_loss`ほか3件 | 間隔2で番号2の検証損失が欠けた記録の拒否を期待したが、4行が受理された。 |
| C05 | `test_aborted_request_does_not_consume_next_requests_retries` | 次の要求の送信は初回と再試行5回の計6回を期待したが、5回であった。 |
| C06 | `test_seed_timeouts_are_recorded_and_later_requests_continue` | ランキングとチームのそれぞれのタイムアウトの後に、続くチームへの要求を期待したが、要求されなかった。 |
| C07 | `test_renderer_preserves_identifiers_excludes_ranked_training_from_table1_and_handles_missing_session_cost`の拡張 | 名前つきの3種の区間を期待したが、両方が有効なペアの区間だけが名前なしで出た。 |
| C08 | `test_vast_resumes_colab_checkpoint_without_repeating_completed_generation`の書き直しほか5件 | 生成を行った機械の値（スレッド数6、GPUあたり6、GPU 1台）を期待したが、学習だけを再開した機械の値（40、10、4）が記録された。起動の呼び出しが失敗した機械の事例では、実際に起動した機械の値（5、5、1）を期待したが、失敗した機械の値（12、3、4）が記録された。 |
| C09 | `included_chunks_rejects_overflowing_positions`、`saved_counts_overflow_does_not_commit_summary` | 失敗が返ることを期待したが、範囲を決める処理は`Some(2)`を返し、合計する処理は成功して要約のファイルを確定した。 |
| C10 | `test_joining_generation_rejects_different_immutable_files` | 内容の違う同名の塊と設定のファイルのそれぞれでエラーを期待したが、エラーが出なかった。 |

主エージェントは、候補の複製にあるPythonの本番コード3ファイルだけを基準のコミットの内容に差し替えて、回帰テストを実行し直した。
`test_fetch_lishogi_games.py`は15件のうち失敗1件とエラー2件になり、`test_loop_phase6.py`は21件のうちサブテスト3件が失敗した。
C06の2件がエラーになるのは、次の項に書く差分のレビューを受けて回帰テストから`TimeoutError`の捕捉を外したので、修正前のコードでは捕捉されない`TimeoutError`がそのままテストへ届くからである。
`tests.test_runner`は、修正で足したエラーの型を読み込めずに実行前に止まるので、この差し替えでは失敗の内容を確かめられず、下の変異で検出力を確かめた。

### 差分のレビューを受けた追加の修正

実装の差分は、モデルの系統が異なる2つの分析者（GPT系とGemini系）にレビューさせた。
採った指摘は次のとおりである。

- C08について、`launch.json`を起動の呼び出しの前に書くと、起動に失敗した機械の構成が残るという指摘を採り、書く時点を起動の成功の直後に改めた。
- C08について、生成の途中で機械を替えて再起動する事例、`launch.json`の値の検査が実行される事例、および再起動のときに不正な`launch.json`を拒否する事例がないという指摘を採り、テストを足した。
- C02について、非数と無限大と範囲外の事例が引数の片側に偏っているという指摘を採り、事例を足した。同じレビューの指摘を採り、順序の誤りを表すエラーの表示から、コマンドの引数の名前を除いた。
- C06について、回帰テストが`TimeoutError`を捕捉して失敗の原因を隠すという指摘を採り、捕捉を外した。
- C10について、塊の集計のファイルだけが違う事例を足した。

採らなかった指摘は1件である。
C03について、整数の解析のエラーを文字列に変換する既存の処理を型つきに改める案は、修正の前からある処理であり、設計書の項目に対応しないので採らなかった。

### 変異による検出力の確認

主エージェントは、修正した本番コードの分岐に、仕様上の振る舞いを変える36種類の変異を1つずつ入れてテストを実行した。

| 番号 | 項目 | 入れた変異 | 結果 |
|---|---|---|---|
| R02a | C02 | 上限を600から601に緩める | 検出 |
| R02b | C02 | H0の上限の比較`>`を`>=`に変えて600を拒否する | 検出 |
| R02c | C02 | 順序の検査を期待得点ではなくEloの値で行う | 検出 |
| R02d | C02 | 有限性の検査を除く | 検出 |
| R02e | C02 | 絶対値を取らずに上限だけを検査する | 検出 |
| R02f | C02 | H1の有限性の検査を無限大だけの検査に弱める | 検出 |
| R02g | C02 | H0の有限性の検査を非数だけの検査に弱める | 検出 |
| R02h | C02 | H0は下限だけ、H1は上限だけを検査する | 検出 |
| R03a | C03 | 保存済みの条件の復元で、検査つきの変換を切り捨ての変換に替える | 検出 |
| R04a | C04 | 間隔の倍数の行の検査を除く | 検出 |
| R04b | C04 | すべての行に検証損失を求める | 検出 |
| R04c | C04 | 間隔の指定がなくても間隔2として検査する | 検出 |
| R04d | C04 | `--validation-patience`の指定がなくても間隔を渡す | 最初は生存、テストの追加の後に検出 |
| R09a | C09 | 合計の加算を、桁あふれのときに折り返す加算に戻す | 検出 |
| R09b | C09 | 範囲を決める処理の加算を、桁あふれのときに折り返す加算に戻す | 検出 |
| R09c | C09 | 合計から局面数の欄を省く | 検出 |
| P05a | C05 | 再試行の上限を5回から4回に減らす | 検出 |
| P05b | C05 | 再試行の上限を5回から6回に増やす | 検出 |
| P05c | C05 | 再試行の回数を要求の間で持ち越す | 検出 |
| P06a | C06 | ランキングの取得から`TimeoutError`の捕捉を除く | 検出 |
| P06b | C06 | チームの取得から`TimeoutError`の捕捉を除く | 検出 |
| P07a | C07 | 勝ちと仮定した区間の出力を除く | 検出 |
| P07b | C07 | 負けと仮定した区間の名前で、勝ちと仮定した区間の値を出す | 検出 |
| P07c | C07 | 両方が有効なペアの区間の名前を変える | 検出 |
| P08a | C08 | 再起動のたびに`launch.json`を上書きする | 検出 |
| P08b | C08 | `launch.json`がなく設定のファイルがある状態での拒否を除く | 検出 |
| P08c | C08 | サイクルの記録に、再開した機械の値を書く | 検出 |
| P08d | C08 | 値の検査で0を受理する | 検出 |
| P08e | C08 | スレッド数がGPUあたりのスレッド数とGPUの数の積に等しいことの検査を除く | 検出 |
| P08f | C08 | 値の型の検査で真偽値を受理する | 検出 |
| P08g | C08 | 再起動のときの`launch.json`の検査を除く | 最初は生存、テストの追加の後に検出 |
| P08h | C08 | `launch.json`を起動の呼び出しの前に書く | 検出 |
| P10a | C10 | 合流のときの照合の呼び出しを除く | 検出 |
| P10b | C10 | 設定のファイルを照合の対象から外す | 検出 |
| P10c | C10 | 合流のときの照合の分岐に入らない | 検出 |
| P10d | C10 | 手元にある塊を照合の対象から外す | 検出 |

R04dとP08gは、最初の実行では生き残った。
R04dには、`--validation-patience`を指定せずに検証の間隔を変えて再開する事例（`resume_without_patience_can_change_validation_interval`）を足し、P08gには、不正な`launch.json`が残る状態からの再起動を拒否する事例（`test_generation_restart_rejects_invalid_saved_launch_settings_before_starting`）を足して、どちらも検出されることを確かめた。
最終のテストに対して生き残った変異は0件である。
変異は作業ツリーの外の複製に入れたので、候補のコミットには残っていない。

### マージ前の検査と検証4項目の結果

設計書の「検証」節が定める4項目の結果は次のとおりである。

1. 標準のマージ前の検査一式は、全18コマンドが失敗0件で成功し、総経過時間は約5分であった。主な内訳は、4構成のclippyと時計の例外の照合を行う`check_clock_exceptions.py`に37秒、`cargo nextest run --workspace`に124秒、`run_feature_only_tests.sh`に61秒、4構成のdoctestに計25秒、`check_msrv.sh minase-core`に7秒、および`check_msrv.sh minase`に41秒である。`cargo nextest run --workspace`は、理由つきの除外37件を除く2,699件がすべて通った。あわせて実行した`check_doc_links.py`と`check_research_archive.py`も成功した。
2. 変更したファイルに対応するPythonのテストでは、`test_fetch_lishogi_games.py`の15件、`test_loop_phase2.py`の17件、`test_loop_phase3.py`の15件、`test_loop_phase5.py`の30件、`test_loop_phase6.py`の21件、および`test_loop_phase7b.py`の17件が、Python 3.14.10とPython 3.11.15の双方で失敗0件で通った。`test_loop_phase1.py`は、48件のうち`test_startup_reconciliation_holds_unresolved_rental_reservation`の1件が、双方のPythonで失敗した。この1件は、基準のコミット`2f1e4ff5`の`master`の作業ツリーでも同じ検証文（期待値15.0に対して実際の値20.0）で失敗する。フェーズ2は、このテストと、このテストが確かめる`scripts/loop/runner.py`および費用の台帳を変更していない。`tools/train/zero`のテストは、開発用のコンテナの中の`tests.strict_run`が388件を失敗0件かつスキップ0件で通し、テストの所要時間は196秒であった。
3. `bench`の探索結果の比較では、`check_bench_unchanged.py --direct`が基準と候補のそれぞれのリリースバイナリをビルドし、深さ16のαβ探索と3条件のモンテカルロ木探索（1ノード、800ノードかつバッチ1、および800ノードかつバッチ256）の計4条件を実行して、経過時間127秒、`search results match`で成功した。
4. 差分の照合では、基準と候補の差分21ファイル（839行の追加、132行の削除）を主エージェントが読んだ。そのうちテストを除く本番コードの変更は16ファイルであり、すべて上の「対象」節の表の項目に対応する変更であった。

## 結論

項目C02からC10の9項目を修正し、修正前の失敗の観測、36種類の変異による検出力の確認、マージ前の検査、および`bench`の探索結果の一致を確かめた。
ただし、`scripts/loop/`のテストのうち基準の`master`で既に失敗している1件が候補でも失敗するので、設計書の「検証」節の2は、この1件を除いて成功したという判定にとどまる。
