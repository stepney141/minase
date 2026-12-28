# 影響の小さい14項目の修正の検証（フェーズ3）

## 目的

[テストの棚卸し監査が見つけた契約違反を修正する設計書](../../plans/archived/test-audit-contract-fixes.md)のフェーズ3（項目C11からC24）の修正版を、フェーズ2の候補のコミットと比べ、回帰テストが修正の有無を見分けること、マージ前の検査一式が通ること、および固定の局面を探索するコマンド`bench`の探索結果が一致することによって、フェーズ3の完了の条件を満たすかを判定する。

用語と役割の分担は、[フェーズ2の記録](test-audit-contract-fixes-phase2.md)と同じである。

## コマンドライン

検証日は2026年12月28日（日本標準時）である。
特に断らない限り、コマンドはリポジトリの作業ツリー`data/worktrees/test-audit-contract-fixes`のルートで実行した。
単体テストと`bench`の照合は固定の入力と差し替えた外部境界だけを使うため、乱数のシードの指定はない。

変異の確認は、フェーズ2と同じく、作業ツリーとは別の場所に作った候補の複製に変異を1つずつ入れ、次のテストを実行して行った。

```console
compute cargo nextest run -p minase-core notation position
compute cargo nextest run -p minase protocol::cecp usi_random harness::resume zero_selfplay search::alphabeta::tests::limits
compute cargo nextest run -p minase-trainer nnue::simple::bench diagnostics
python3 tools/lishogi-bot/tests/strict_run.py unit
(cd tools/train/zero && OMP_NUM_THREADS=1 MKL_NUM_THREADS=1 python -m unittest tests.test_runner tests.test_rl)
```

設計書がフェーズ3の完了の条件として求める連続実行は、次のコマンドをそれぞれ10回繰り返して行った。

```console
compute cargo nextest run -p minase -E 'test(final_royal_only)'
(cd tools/lishogi-bot && python3 -m unittest -q tests.unit.test_driver_faults -k stream_404)
```

標準のマージ前の検査18コマンドと文書の検査2コマンドは、フェーズ2の記録と同じものを実行した。

変更したファイルに対して[テスト運用の手引き](../../guides/testing-operations.md)が求める検査として、次を実行した。
このうち`tools/train/zero`のテストは、候補のコミットを取り出した複製を対象に、メモリとスワップの合計の上限を12 GiBにした[開発用のコンテナ](../../guides/dev-container.md)の中で実行した。

```console
python3 tools/lishogi-bot/tests/strict_run.py unit
cargo build --locked -p minase --bin minase
MINASE_BIN="$PWD/target/debug/minase" MINASE_TEST_NET="$PWD/crates/minase/nets/test-layer-stack.bin" \
  python3 tools/lishogi-bot/tests/strict_run.py integration
docker exec -e OMP_NUM_THREADS=1 -e MKL_NUM_THREADS=1 minase-tacf-main-dev-1 bash -c \
  'source /opt/minase-zero/env.sh && (cd tools/train/zero && uv run --frozen python -m tests.strict_run)'
```

最後に、基準と候補の2つのコミットの間で`bench`の探索結果を直接照合し、本番コードの差分を読んだ。

```console
python3 scripts/bench/check_bench_unchanged.py --direct \
  c9f870b8059ebfdaf2be535f6f0fdb2f5307afbb \
  1d64fc7e74d529d7d5fee4619a04f039b9f9ebbb
git diff c9f870b8059ebfdaf2be535f6f0fdb2f5307afbb..1d64fc7e74d529d7d5fee4619a04f039b9f9ebbb -- crates tools
```

## 対象

比較の基準は、フェーズ2の候補のコミット`c9f870b8059ebfdaf2be535f6f0fdb2f5307afbb`である。
マージする候補は、ブランチ`test-audit-contract-fixes`のコミット`1d64fc7e74d529d7d5fee4619a04f039b9f9ebbb`であり、基準の上に次の10個のコミットを積んでいる。

| コミット | 項目 | 本番コードの変更 |
|---|---|---|
| `ad275e59` | C11 | `crates/minase/src/search/alphabeta/deepening.rs`で、主ワーカーが、反復の完了を通知した直後に停止の印を確かめ、立っていれば停止理由`ExternalStop`で反復深化を抜ける。補助ワーカーは、反復を始める前に、外部からの停止の要求とチーム全体の停止の印を確かめる。`SearchLimits`のdocコメントを、無期限の探索が深さの上限や根での勝ちの確定で自然に終わる場合があるという記述に直した。 |
| `1c08b8bc` | C13、C14 | `crates/minase-core/src/position/validate.rs`の`Position::validate`が、駒の種類ごとの升の集合の重なりを`ColorAggregateMismatch`で拒否し、先獅子の記録の升に手番側の駒がある状態を`InvalidLionCapture`で拒否する。 |
| `6bd76542` | C15、C16 | `crates/minase-core/src/notation/sfen.rs`が、成りの記号`+`の直後が英字でない入力に`MissingPromotedPiece`を返す。`crates/minase-core/src/notation/usi.rs`が、末尾の記号を外した残りに成りか不成の記号がある入力に`InvalidSuffix`を返す。 |
| `545527fd` | C17、C18 | `crates/minase/src/protocol/cecp.rs`で、`st`がミリ秒へ直して0になる値を拒否して直前の値を保つ。`new`が、深さの制限`sd`を外し、エンジンの残り時間を`level`の持ち時間（未指定なら未設定）へ戻し、相手の残り時間を未設定にする。`st`と`level`の設定は保つ。 |
| `4c9c5580` | C19 | 校正用のエンジン`usi-random`が、局面が同期していないときの`go`に、`bestmove`を出さずにエラーの行を出す。そのための照会のメソッド`has_synchronized_game`を`crates/minase/src/protocol/usi.rs`に足した。 |
| `e88f4468` | C20 | `crates/minase/src/harness/resume.rs`が、再開した実行のエンジンの表示名に接頭辞`cecp:`を付け、引数がないときに末尾へ空白を付けない。 |
| `fccb012c` | C21 | `crates/minase/src/bin/minase/zero_selfplay/output.rs`の要約が、経過時間が0のとき速度を0と出す。 |
| `dc08e3e9` | C12、C22 | `crates/minase-trainer/src/nnue/simple/bench.rs`の見積もりが、第1層の重み減衰が正のとき、最適化の更新を省略できる割合を0と報告する。`crates/minase-trainer/src/diagnostics/mod.rs`が、リンク先のないシンボリックリンクの出力先を、既に存在するものとして拒否する。 |
| `e05114a6` | C23 | `tools/lishogi-bot/lishogi_bot/runner.py`が、対局のストリームのHTTP 404を、対局の状態機械の終局の処理へ渡す。 |
| `1d64fc7e` | C24 | 乱数の種の台帳の全行を検査する処理を`tools/train/zero/minase_zero/rl.py`にまとめ、同じ名前の種を再利用するかを判断する前に実行する。 |

項目C14の検査の追加は、設計書が条件とした、フィーチャ`invariants`を有効にした`minase-core`と`minase`の全テストが通ることを確かめたうえで採った。

## 環境

検証は、フェーズ2と同じ作業機`whitebase`と、同じ版のツールチェーンおよびPythonで実行した。
検証の実行中、同じ計算機で並行して動いていた棋力測定や係数調整はなかった。
マージ前の検査の一部は、変異の確認のビルドと重なって走った。
どれも結果が負荷に依存しない検査であり、影響を受けたのは所要時間だけである。

## 結果

### 項目ごとの判定と、修正前の失敗の観測

14項目の結果は、すべて「修正した」である。
実装役は、項目ごとに回帰テストを先に書き、本番コードを直す前に実行して、次の表の失敗を検証文の不一致として観測した。

| 項目 | 回帰テスト | 修正前に観測した失敗 |
|---|---|---|
| C11 | `final_royal_only_main_worker_observes_stop_after_progress`、`final_royal_only_auxiliary_worker_does_not_start_when_team_stopped`ほか1件 | 主ワーカーの停止理由は`ExternalStop`を期待したが`DepthCompleted`であった。補助ワーカーの完了した深さは0を期待したが2であった。 |
| C12 | `skip_fractions_distinguish_previous_present_and_cumulative_marks`の拡張 | 重み減衰が正のときの最適化の省略の割合は、初回、最終、および平均とも0を期待したが、約0.9857であった。 |
| C13 | `validate_rejects_overlapping_kind_bitboards` | `ColorAggregateMismatch`を期待したが、`Ok(())`が返った。 |
| C14 | `validate_rejects_lion_capture_on_side_to_move_only` | `InvalidLionCapture`を期待したが、`Ok(())`が返った。 |
| C15 | `promotion_marker_requires_a_piece_letter` | `+111`に`MissingPromotedPiece`を期待したが、`UnsupportedPiece`が返った。 |
| C16 | `suffix_is_rejected_inside_the_move_even_with_a_final_suffix` | `7g+7d+`に`InvalidSuffix`を期待したが、`InvalidSquare`が返った。 |
| C17 | `st_rejects_zero_milliseconds_without_overwriting_fixed_time` | `st 0`にエラーの行を期待したが、出力がなかった。 |
| C18 | `new_game_restores_clocks_and_clears_depth_without_discarding_configuration`、`new_and_level_clear_the_stored_opponent_time`の書き直し | `new`の後のエンジンの残り時間は未設定を期待したが、前の対局の値60,000 msが残った。 |
| C19 | `rejected_position_blocks_go_without_advancing_rng` | 未同期の`go`にエラーの行を期待したが、`bestmove 7j6h`が返った。 |
| C20 | `restored_command_name_matches_new_run` | 表示名`engine`を期待したが、末尾に空白の付いた`engine `が返った。 |
| C21 | `positions_per_second_is_zero_without_elapsed_time` | 0を期待したが、無限大が返った。 |
| C22 | `dangling_output_symlink_is_rejected_before_opening_input` | 「既に存在する」のエラーを期待したが、入力がないというエラーが返った。 |
| C23 | `test_initial_stream_404_records_finish_without_starting_engine`、`test_reconnect_stream_404_drains_bestmove_before_quit_and_finish` | 最初の接続の事例では終了の記録を期待したが、切断の記録しかなかった。再接続の事例では通常の終了を期待したが、強制の終了になった。 |
| C24 | `test_seed_reuse_rejects_corrupt_ledger_without_writing` | 食い違いのある台帳での再利用の拒否を期待したが、エラーが出なかった。 |

主エージェントは、候補の複製にある、C23とC24が変更したPythonの本番コード4ファイル（`tools/lishogi-bot/lishogi_bot/`の`runner.py`と`session.py`、および`tools/train/zero/minase_zero/`の`runner.py`と`rl.py`）だけを基準のコミットの内容に差し替えて、回帰テストを実行し直した。
`tools/lishogi-bot`のユニットテストは64件のうちC23の2件が失敗し、`tests.test_runner`と`tests.test_rl`は166件のうちC24のサブテスト4件が失敗した。
どれも検証文の不一致による失敗である。

### 差分のレビューを受けた追加の修正

実装の差分は、モデルの系統が異なる2つの分析者（GPT系とGemini系）にレビューさせた。
どちらも、修正が必須の指摘を挙げなかった。
採った指摘は次のとおりである。

- C11について、補助ワーカーがチーム全体の停止の印だけを見ると、主ワーカーが外部からの停止の要求に気づくまでの間に深さの上限まで進めるという指摘を採り、補助ワーカーが外部からの停止の要求も直接確かめるようにした。設計書の「設計判断」節は、補助ワーカーがチーム全体の停止の印を確かめると定めており、この変更はそれに検査を1つ足すものである。停止の印が立っていない探索の結果は変わらない。
- C11について、探索の制限の種類を表す非公開の列挙子のコメントが、直した公開のdocコメントと食い違うという指摘を採った。
- C18について、`sd`を`new`より前に送っている統合テストが1件残っているという指摘を採り、順序を直した。
- C24について、台帳の行が持つ種の範囲の両端を同時に壊した事例では片方だけを検査する実装を見分けられないという指摘を採り、下端だけ、上端だけ、および再利用の対象でない行の登録の時刻だけを壊した事例に分けた。

採らなかった指摘は1件である。
C23の状態機械に足したメソッドへ、終了済みの状態での再入を防ぐ検査を入れる案は採らなかった。
呼び出し元は最初の終了の動作で処理を抜けるので、その状態でこのメソッドが呼ばれることがないからである。

### 変異による検出力の確認

主エージェントは、修正した本番コードの分岐に、仕様上の振る舞いを変える29種類の変異を1つずつ入れてテストを実行した。

| 番号 | 項目 | 入れた変異 | 結果 |
|---|---|---|---|
| M11a | C11 | 主ワーカーの、通知の直後の停止の検査を除く | 検出 |
| M11b | C11 | 補助ワーカーの、反復の境界の検査を除く | 検出 |
| M11c | C11 | 補助ワーカーが、チーム全体の停止の印だけを見る | 検出 |
| M11d | C11 | 補助ワーカーが、外部からの停止の要求だけを見る | 検出 |
| M12a | C12 | 重み減衰にかかわらず、最適化の省略の割合を記録する | 検出 |
| M12b | C12 | 重み減衰の条件を反転する | 検出 |
| M13 | C13 | 種類ごとの集合の重なりの検査を除く | 検出 |
| M14a | C14 | 先獅子の記録の升の検査を除く | 検出 |
| M14b | C14 | 手番側ではなく相手側の駒を拒否する | 検出 |
| M14c | C14 | 駒の色にかかわらず、駒のある升を拒否する | 検出 |
| M15a | C15 | `+`の直後が英字であることの検査を除く | 検出 |
| M15b | C15 | `+`の直後が数字であっても受理する | 検出 |
| M16 | C16 | 末尾より前の記号の検査を除く | 検出 |
| M17 | C17 | 0 msの拒否を除く | 検出 |
| M18a | C18 | `new`で深さの制限を外さない | 検出 |
| M18b | C18 | `new`でエンジンの残り時間を、`level`の持ち時間ではなく未設定にする | 検出 |
| M18c | C18 | `level`の持ち時間を設定として保持しない | 検出 |
| M18d | C18 | `new`が相手の残り時間だけを消す（修正前の動作） | 検出 |
| M18e | C18 | `new`で固定時間`st`も消す | 検出 |
| M18f | C18 | `new`でエンジンの残り時間を戻さない | 検出 |
| M19 | C19 | 未同期の`go`の拒否を除く | 検出 |
| M20a | C20 | 接頭辞`cecp:`を付けない | 検出 |
| M20b | C20 | プログラムの名前の後に常に空白を付ける | 検出 |
| M21 | C21 | 経過時間が0のときの分岐を除く | 検出 |
| M22 | C22 | リンクをたどる照会に戻す | 検出 |
| P23a | C23 | 404で終局の処理を通らずに終わる（修正前の動作） | 検出 |
| P24a | C24 | 全行の検査より前に、同じ名前の行を返す | 検出 |
| P24b | C24 | 再利用のときに、種と対局数の一致を確かめない | 検出 |
| P24c | C24 | 再利用を許していない呼び出しでも、同じ名前の行を返す | 検出 |

最終のテストに対して生き残った変異は0件である。
P24cは、`tests.test_runner`だけを実行した最初の確認では検出されず、種の登録のコマンドを確かめる既存のテストがある`tests.test_rl`を加えて実行すると検出された。
M11bは、差分のレビューを受けた追加の修正の前の、補助ワーカーがチーム全体の停止の印だけを見ていたコードに入れ、M11cとM11dは追加の修正の後のコードに入れた。

### 連続実行

設計書が求める10回の連続実行は、C11とC23のどちらのテストでもすべて成功した。
対象は、C11の3つのテスト（主ワーカー1件と補助ワーカー2件）と、C23の2つのテストである。
どのテストも、実時刻の待機を使わず、手動で進める時計か、スレッドの間のイベントとキューで順序を制御している。

### マージ前の検査と検証4項目の結果

設計書の「検証」節が定める4項目の結果は次のとおりである。

1. 標準のマージ前の検査一式は、全18コマンドが失敗0件で成功した。`cargo nextest run --workspace`は、理由つきの除外37件を除く2,712件がすべて通った。あわせて実行した`check_doc_links.py`と`check_research_archive.py`も成功した。
2. 変更したファイルに対応する検査では、`tools/lishogi-bot`のユニットテスト64件と、実際の`minase`を起動する統合テスト2件が、失敗0件で通った。`tools/train/zero`のテストは、開発用のコンテナの中の`tests.strict_run`が389件を失敗0件かつスキップ0件で通し、テストの所要時間は196秒であった。フェーズ3は`scripts/`の下を変更していないので、同手引きが`scripts/`の変更に対して求める検査は対象にならない。
3. `bench`の探索結果の比較では、`check_bench_unchanged.py --direct`が基準と候補のそれぞれのリリースバイナリをビルドし、フェーズ2と同じ4条件を実行して、経過時間161秒、`search results match`で成功した。
4. 本番コードの差分の照合では、基準と候補の差分24ファイル（635行の追加、90行の削除）を主エージェントが読んだ。テストだけのファイル7つを除く17ファイルの変更は、すべて上の「対象」節の表の項目に対応する変更であった。

## 結論

項目C11からC24の14項目を修正し、修正前の失敗の観測、変異による検出力の確認、C11とC23の10回の連続実行、マージ前の検査、および`bench`の探索結果の一致によって、フェーズ3の完了の条件を満たした。
