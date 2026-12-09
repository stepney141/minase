# 停止点の削除と、書き直したテストおよび整合検査の検出力の確認（フェーズ2）

## 目的

[本番のコードからテスト専用の項目を取り除き、再発を検査で防ぐ設計書](../../plans/archived/remove-test-only-code-from-production.md)のフェーズ2の完了の条件を確かめた結果を記録する。
フェーズ2では、αβ探索の探索器の中にあったテスト用の停止点を消した。停止点は、テストが指定した手の数に達したところで、テストが指定した理由で探索を止め、そのときの探索の状態を保存する仕掛けであり、属性`#[cfg(test)]`で本番の型と関数の中に置かれていた。
停止点を使っていた7か所のテストは、判断を持つ部品を直接呼ぶテストか、本番にもある停止の仕組みで止めるテストに書き直した。あわせて、探索の関数`negamax`と`quiesce`の入口に、フィーチャ`invariants`（`cargo test`で常に有効になり、出荷のビルドには入らない整合検査のフィーチャ）で囲んだ検査を足した。
確かめるのは、検査のスクリプト`scripts/ci/check_cfg_test.py`の違反が0件になったことと、[フェーズ0の記録](remove-test-only-code-from-production-phase0.md)が定めた13通りの変異のそれぞれを、同じ記録が定めた検査かテストが見つけることである。変異は、検査の検出力を確かめるために実装へ一時的に入れる誤りである。

## コマンドライン

確認は2026年12月10日に行った。

```console
python3 scripts/ci/check_cfg_test.py
cargo fmt --all --check
python scripts/ci/check_clock_exceptions.py
cargo nextest run --workspace
scripts/ci/run_feature_only_tests.sh
cargo nextest run -p minase --lib --features embedded-pst-search
```

変異は、フェーズ2の変更を写した一時的な作業ツリーに、フェーズ0のパッチを1つずつ当て、次のコマンドでテストを実行してから戻した。13個のパッチは、どれも手を加えずに当たった。

```console
git apply mutations/<番号>.patch
cargo nextest run -p minase --lib -j 6 --no-fail-fast
git apply -R mutations/<番号>.patch
```

## エンジン

対象は、ブランチ`remove-test-only-code-from-production`の、フェーズ2の実装のコミットである。比較の基準は、その親の`05879a88`である。
棋力や速度の測定ではないので、対局はしていない。

## 環境

確認に使った計算機は作業機（Intel Core Ultra 7 265KF、20コア20スレッド）であり、コンパイラはrustc 1.100.0（`0ef1bc386` 2026-11-09）、cargo-nextestは0.9.152である。

## 結果

### 違反と検査

検査のスクリプトの違反は0件になった。
`cargo fmt`は成功した。`check_clock_exceptions.py`が行う、4つの構成のclippyと、時計を読む操作と待つ操作の例外の一覧との照合も成功し、一覧に差は出なかった。`cargo nextest run --workspace`、調整ビルドでだけコンパイルされるテスト、およびフィーチャ`embedded-pst-search`を有効にしたテストは、すべて成功した。

### 入口の整合検査

`negamax`と`quiesce`の入口の検査は、次を確かめる。
経路（根から現在のノードまでに指した手の列）に積んだ手の数が、根からの手数に等しい。経路に積んだ反復のキー（同一局面の反復の判定に使う局面のキー）の数が、それより1多い。
親が着手の取り消しのための情報を保存している子では、さらに、経路の末尾の反復のキーが、子の局面から独立に計算した反復のキーと一致することと、経路の末尾の手の記録が、親が保存した着手、動かす前の駒、および取った駒と一致することを確かめる。null move（手番を渡す手）の記録は、空でなければならない。
深い位置から探索を始めるテストが補助の関数`set_test_path_ply`で積む仮の経路には、親の取り消しの情報がないので、長さだけを確かめる。

### 書き直した7か所

停止を、2手目を読ませないための観測の手段として使っているだけのテストでは、停止の理由を期待値にしない。確かめたい判断が停止の理由に依存しないからである。

| 箇所 | 確かめる判断 | 書き直した後に確かめる場所と、止め方 |
|---|---|---|
| `partial.rs` | 時間の上限で止まったときに、その反復の途中の結果を採るかどうか | 採否の規則は、部品`RootResults`に探索の窓、終えた手、および停止の理由を直接与えて確かめる。探索の窓を開き直す処理が部品へ伝わることは、実際の探索の1例で確かめ、テストが時刻を進める時計を使って、時間の上限による停止を起こす |
| `repetition_band.rs`の通常の探索 | 置換表に反復の帯（同一局面の反復による勝ち負けにだけ使う評価値の範囲）の値があっても打ち切らず、置換表の手を先に読む | 打ち切らないことは、`negamax`の入口のテストで確かめる。先に読むことは、ノード数の上限1で2手目の前に止めて確かめる。停止の理由は期待値にしない |
| `repetition_band.rs`の静止探索 | 同じ判断を、静止探索で確かめる | 打ち切らないことは、既存の入口のテストで確かめる。先に読むことは、ノード数の上限1で止めて確かめる。停止の理由は期待値にしない |
| `repetition_tree.rs` | 子の探索が途中で止まったときと正常に終わったときの両方で、局面、経路、およびnull moveの境界が元に戻る | `search_move`を呼ぶ側で、戻った後の状態を確かめる。0手で止める場合は探索の前に外部からの停止のフラグを立て、1手と2手で止める場合はノード数の上限を使う。停止の理由は期待値にしない |
| `path_state.rs`の静止探索 | 捕獲の手で経路に積む記録とキーが正しく、止まった後に経路が元に戻る | 記録とキーは、子の`quiesce`の入口の整合検査で確かめる。元に戻ることは、ノード数の上限1で止め、呼ぶ側で確かめる |
| `path_state.rs`の通常の探索 | 通常の手で経路に積む記録が正しい | `negamax`の入口の整合検査で確かめる。止まった後に元に戻ることは、`repetition_tree.rs`のテストにまとめた |
| `repetition_prohibition.rs` | 成りの権利を持つ駒のある局面で、経路には反復のキーを積み、置換表には置換表のキーで保存する | 実際の探索を子まで進め、`negamax`の入口の整合検査で反復のキーを確かめる。置換表は、呼ぶ側で置換表のキーで引いて確かめる |

`cargo nextest list -p minase --lib`のテストの名前は、5件が改名、1件が追加であり、削除はない。追加は`repetition_band::negamax_wide_window_rejects_repetition_band_tt_cutoff`である。

### 変異

13通りのすべてで、コンパイルが通り、フェーズ0の記録が定めた検査かテストが失敗した。テストの名前は、`search::alphabeta::tests::`を省いて書く。失敗したテストの全件は[failed-tests.tsv](remove-test-only-code-from-production-phase2/failed-tests.tsv)にある。

| 変異 | 内容 | 失敗した検査かテスト |
|---|---|---|
| 1 | 通常の手で経路に積む反復のキーを、置換表のキーに取り替える | `negamax`の入口の整合検査（`search path repetition key at ply 1`）。この検査のパニックで失敗したテストは`repetition_prohibition::articles_31_r2_r3_and_23_p2_live_paths_keep_promotion_rights_in_tt` |
| 2 | null moveの直後に積む反復のキーを、親のノードのキーに取り替える | `negamax`の入口の整合検査。この検査のパニックで失敗したテストは`negamax::null_move_two_jittos_repeat_post_null_position` |
| 3 | 静止探索でだけ、捕獲した駒の記録を積まない | `quiesce`の入口の整合検査（`search path move record at ply 1`）。この検査のパニックで失敗したテストは`path_state::quiescence_restores_path_stacks_after_interrupted_capture` |
| 4a | 通常の手で、子の探索が値を返さずに戻るときに、経路から取り除く前に関数を抜ける | `repetition_tree::article_31_r1_path_stacks_restore_after_moves_and_interruptions` |
| 4b | 同じ誤りを、null moveに入れる | `negamax::article_31_r1_null_moves_restore_repetition_scope_after_completion_or_interruption` |
| 4c | 同じ誤りを、静止探索の捕獲に入れる | `path_state::quiescence_restores_path_stacks_after_interrupted_capture` |
| 5 | 経路へ手の記録とキーを積む処理を、両方とも消す | `negamax`の入口の整合検査（`search path move count at ply 1`） |
| 6 | キーを積む処理だけを消す | `negamax`の入口の整合検査（`search path key count at ply 1`） |
| 7 | 探索の窓を広げて探索し直すときに、途中の結果の記録を開き直す処理を飛ばす | `partial::hard_interruption_in_aspiration_retry_discards_the_previous_window` |
| 8 | 時間の上限で止まったときに、前回の最善手の探索を終える前でも途中の結果を採る | `partial::partial_requires_previous_best_and_non_upper_maximum_in_the_current_window` |
| 9a | 通常の探索で、置換表の反復の帯の値で探索を打ち切る | `repetition_band::negamax_wide_window_rejects_repetition_band_tt_cutoff` |
| 9b | 同じ誤りを、静止探索に入れる | `quiesce::quiescence_tt_cutoff_uses_mate_but_not_repetition_band_values` |
| 10 | 置換表の値を使わないときに、置換表の手も捨てる | `repetition_band::r1_repetition_band_negamax_searches_tt_move_first`と`repetition_band::r1_repetition_band_quiesce_searches_tt_capture_first` |

整合検査とテストで見つけられない変異はなかった。経路を更新する処理を本番のメソッドへ切り出す改修は、設計書が予備の案としていたが、行っていない。

### 本番のコードの差分

本番のコードの差分は、`searcher.rs`の停止点の型、2つのフィールド、その初期化、および`enter_node`の中の分岐の削除と、`invariants`で囲んだ整合検査の追加だけである。`invariants`が無効なビルドのコードは変えていない。
本番のビルドの探索結果の一致は、プルリクエストのCIの親比較（探索結果を変えないと申告したコミットの`bench`の出力を変更前と比べる検査）で確かめる。

## 結論

フェーズ2の完了の条件のうち、手元で確かめられるものを満たした。違反は0件になり、13通りの変異は、フェーズ0の記録が定めた検査かテストで見つかった。
