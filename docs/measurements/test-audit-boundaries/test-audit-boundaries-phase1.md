# 探索と`minase-core`の6項目の境界の整理の検証（フェーズ1）

## 目的

[テストが判断のある段を直接検査できるように本番コードの境界を整える設計書](../../plans/archived/test-audit-boundaries.md)のフェーズ1（項目B01からB06）として、探索（`crates/minase/src/search/`）と合法手生成のライブラリ`minase-core`の変更をフェーズの開始のコミットと比べ、書き直したテストが設計書の挙げる変異を検出するか、除くと決めたテスト専用の項目がソースに残っていないか、および固定の局面を探索するコマンド`bench`の探索結果が一致するかを判定する。

本記録では、テストが働くことを確かめるために本番コードへ一時的に入れる誤りを**変異**と呼ぶ。
相手の手番の間に予想手の先を探索することを**先読み**、予想が当たったという通知を**的中**、探索の深さを1ずつ増やす繰り返しの1回を**反復**、的中の前に始めた反復が予算に収まるかの判定のやり直しを**当て直し**と呼ぶ。
作業の役割の呼び名（主エージェント、実装役、および差分のレビューを行う分析役）は、設計書の「前提の知識」節と「実装フェーズ」節に従う。

## コマンドライン

検証日は2026年12月28日（日本標準時）である。
特に断らない限り、コマンドは作業ツリー`data/worktrees/test-audit-boundaries`のルートで実行した。
乱数の種の指定はない。
同じ計算機でほかの計算が動いていたので、`cargo`のコマンドには`nice -n 19`と、メモリの上限をかけるラッパーコマンド`compute`を付けた。

フェーズの変更に関わるテストは、次のコマンドで実行した。

```console
cargo fmt --all --check
cargo nextest run -p minase-core -p minase -j 8
```

`bench`の探索結果は、次のコマンドで直接照合した。

```console
python3 scripts/bench/check_bench_unchanged.py --direct \
  bc5216ad18cef4c99b288920b1084235aa78d942 \
  d3be8c07ec30b267cfb32d5a0fb03767a37997b1
```

変異は、対象のコミットを`git worktree add --detach`で`/tmp`の下へ取り出した別の作業ツリーに1つずつ入れ、ビルドの出力先を`CARGO_TARGET_DIR`で`/tmp`の下へ向けて、次の形のコマンドで確かめた。
作業ツリーの本番コードには、変異を残していない。

```console
cargo nextest run -p minase --lib -j 6 --no-fail-fast -E 'test(/<対象のモジュールの正規表現>/)'
```

除いた項目は、次のコマンドで数えた。

```console
grep -c "fn capacity" crates/minase-core/src/movegen/search_captures.rs
grep -rn "read_record\|iteration_hook" crates/minase/src/search/alphabeta | wc -l
```

## 対象

フェーズの開始のコミットは`bc5216ad18cef4c99b288920b1084235aa78d942`であり、フェーズの終わりのコミットは`57d6cf183f2d657c55857c3ea3d6bceef2bd55f0`である。

| コミット | 項目 | 変更 |
|---|---|---|
| `ae02bf26` | B01 | `minase-core`の`CaptureCache::capacity`を削除した。互換性を壊す変更の印を付けた。 |
| `9269c458` | B06 | `TreeViolation::PendingPath`が持つ理由を、5つの列挙子を持つ`PendingPathReason`にした。文字列にしたときの文言は変えていない。互換性を壊す変更の印を付けた。 |
| `d3be8c07` | B02からB05 | B02では、`capture_history.rs`の`read_record`を除いた。B03では、履歴の表をワーカーごとの組として順に貸し出す`HistoryTables::for_workers`を切り出した。B04では、反復深化の反復の開始のフック`iteration_hook`を除き、完了した反復の結果から次の反復の先読みの状態を作る`IterationBudgets::next_ponder_iteration`、的中の後の当て直しと詰みによる早期の停止を判定する`PonderIteration::stops_on_hit`、および時計の確認のときに止める理由を決める`clock_stop_reason`を切り出した。B05では、環境変数の値を引数で受け取る`Engine::with_cache_home`を切り出した。 |
| `57d6cf18` | B04 | 差分のレビューの指摘を受けて、先読みのテストを4か所強めた。本番コードは変えていない。 |

項目B01の`CaptureCache::capacity`の削除は、設計書の確認C（公開の関数の削除を互換性を壊す変更として扱うことの確認）について、利用者が2026年12月28日に削除を認めたことに従う。
`for_workers`、`next_ponder_iteration`、`stops_on_hit`、`clock_stop_reason`、および`with_cache_home`は、どれも非公開か、αβ探索のモジュールの中に限った可視性であり、crateの外から使える項目は足していない。

## 環境

検証は作業機`whitebase`で実行した。
CPUは1ソケット、物理20コア、論理20コアのIntel Core Ultra 7 265KFであり、物理メモリは約30 GiBである。
Rustのツールチェーンには`rustc 1.101.0`とテストランナー`cargo-nextest 0.9.152`を用いた。

同じ作業機では、minaseを無人で改善するループの実行`run-02`が動いており、その評価の対局（探索のノード数で制限する対局、同時対局数4）が検証の間も続いた。
本作業のほかのフェーズのビルドとテストも並行して動いていた。
`bench`の照合とテストは、結果が負荷に依存しない検査であり、所要時間だけが影響を受ける。

## 結果

### 変異による検出力の確認

設計書が挙げる10個の変異は、テストを強めた後の状態で確かめ直すために、フェーズ1から4までの変更を含むコミット`7c6828bd`で、実装とは別に起動したエージェントが主エージェントの指示で入れ、すべてテストの検証文の不一致で検出された。
項目B02からB06が変更したファイルはすべて`crates/minase/src/search/`の下にあり、`7c6828bd`のこのディレクトリは、フェーズの終わりのコミット`57d6cf18`と同じ内容である。

| 項目 | 入れた変異 | 失敗したテスト |
|---|---|---|
| B02 | 捕獲の履歴の更新で減点を適用しない | `capture_history_updates_from_moves_and_records_share_only_the_logical_key`ほか3件 |
| B03 | ワーカー専用の履歴の表のうち、捕獲の履歴だけを逆の順に組にする | `worker_history_loans_follow_worker_order_and_update_the_original_tables` |
| B03 | 最初のワーカーの組だけを返す | `worker_history_loans_follow_worker_order_and_update_the_original_tables` |
| B04 | 完了した反復の予算と安定の判定を、次の反復の状態へ渡さない | `next_ponder_iteration_uses_completed_budget_and_stability` |
| B04 | 的中の前に始めた反復に当て直しを行わない | `hit_rechecks_only_iterations_started_before_hit`、`ponder_long_iteration_stops_on_hit_without_spending_hard_budget`ほか3件 |
| B04 | 詰みによる早期の停止を的中の後に適用しない | `hit_stops_for_mate_even_when_the_prediction_fits` |
| B04 | 当て直しを2回目以降の時計の確認でも行う | `hit_does_not_recheck_a_ponder_iteration_that_already_fit`、`ponder_team_adopts_completed_auxiliary_result_after_main_recheck` |
| B04 | 時間の上限より先に当て直しを判定する | `clock_stop_checks_hard_deadline_before_ponder_recheck` |
| B05 | 構築関数が、渡された値を使わずに既定の場所を設定する | `cache_directory_option_defaults_under_supplied_cache_home` |
| B06 | 2種類の違反で理由の列挙子を取り違える | `rejects_condition6_duplicate_paths`、`rejects_condition6_mixed_selection_rules` |

設計書が挙げる変異のほかに、切り出した処理の主な分岐について、主エージェントが選んだ15個の変異をコミット`d3be8c07`で確かめた。
このうち14個は検出され、1個が生存した。

| 項目 | 入れた変異 | 結果 |
|---|---|---|
| B04 | `check_time`が`clock_stop_reason`の結果を捨てる | 検出（`eligible_hard_interruption_preserves_public_pv_and_root_tt`ほか3件） |
| B04 | 反復深化が`next_ponder_iteration`の結果を探索器へ設定しない | 生存 |
| B04 | 当て直しの条件の「的中より前に始めた」を「的中以前に始めた」にする | 検出（`hit_rechecks_only_iterations_started_before_hit`） |
| B04 | 期限だけの予算では当て直さない、という条件を除く | 検出（`deadline_only_budget_skips_recheck_but_keeps_hard_limit`） |
| B04 | 時間の上限の判定の「以上」を「より大きい」にする | 検出（`clock_stop_checks_hard_deadline_before_ponder_recheck`ほか3件） |
| B04 | 当て直しによる停止の理由を、時間の上限による停止として返す | 検出（`clock_stop_checks_hard_deadline_before_ponder_recheck`ほか2件） |
| B06 | 5つの列挙子のそれぞれを、別の列挙子に取り違える（5個） | すべて検出（`rejects_condition6_`で始まる4つのテスト） |
| B03 | ワーカー専用の3種類の履歴の表のそれぞれを、逆の順に組にする（3個） | すべて検出（`worker_history_loans_follow_worker_order_and_update_the_original_tables`、`threaded_search_routes_each_history_to_its_worker`） |
| B05 | 既定の場所を決める関数へ、渡された値の代わりに未設定を渡す | 検出（`cache_directory_option_defaults_under_supplied_cache_home`） |

生存した変異は、次の節の追加の修正で検出されるようになった。

### 差分のレビューを受けた追加の修正

差分のレビューは、GPT系とGemini系の2つの分析役に同じ差分を渡して行った。
2つの分析役は、本番コードに挙動を変える差分はないと判定し、テストの検出力について次の4点を指摘した。
4点とも採り、コミット`57d6cf18`でテストを強めた。

- 当て直しが最初の1回だけであることのテストは、最初の当て直しで止まる状態から2回呼んでいた。実際の探索で2回目の時計の確認に進むのは最初に止まらなかった場合なので、予測が収まらなかったときだけ検査済みの印を立てる誤りを見つけられなかった。最初の当て直しを通過した後に、開始の時刻を止まる値へ変えても再検査されないことを確かめる形に替えた。
- 探索の途中の入力の照会から的中を伝える代表例は、途中の当て直しを省いても、次の反復の境界で同じ停止理由になり得た。反復が的中の後も続いて完了した場合に外部からの停止を要求する形にし、途中の当て直しを省くと停止理由が変わるようにした。検証は停止理由だけのままである。
- 次の反復の先読みの状態を作るメソッドのテストは、予算と安定の判定だけを検査していた。開始の時刻、検査済みの印の初期値、および詰みによる早期の停止の印も検査するようにした。
- 次の反復を始めるかの判定が、伸び縮みさせた後の予算を使うことを確かめるテストが、既定のフィーチャの構成のテストに残っていなかった。この判定を値だけで検査するテストを足した。

追加の後に実装役が入れた次の変異は、すべて検出された。
最後の行の変異は、対応するテストを足す前には生存していた。

| 入れた変異 | 失敗したテスト |
|---|---|
| 予測が収まらなかったときだけ検査済みの印を立てる | `hit_does_not_recheck_a_ponder_iteration_that_already_fit` |
| `check_time`が`clock_stop_reason`の結果を捨てる | `ponder_long_iteration_stops_on_hit_without_spending_hard_budget`（停止理由が外部からの停止になる） |
| 次の反復の状態の開始の時刻を0にする | `next_ponder_iteration_uses_completed_budget_and_stability`、`ponder_long_iteration_stops_on_hit_without_spending_hard_budget` |
| 詰みによる早期の停止の印を常に偽にする | `next_ponder_iteration_uses_completed_budget_and_stability` |
| 反復深化が`next_ponder_iteration`の結果を探索器へ設定しない | `ponder_long_iteration_stops_on_hit_without_spending_hard_budget` |
| 次の反復を始めるかの判定が、伸び縮みさせる前の予算を使う | `next_iteration_start_uses_scaled_soft_budget` |

### テストを削った項目の検出力

項目B04では、反復の開始のフックを使っていた2つのテストと、探索器を組み立てて時計の判定を確かめていた2つのテストを、切り出した関数とメソッドの値の検査へ移し、先読みのテストのファイルから約440行を除いた。
実際の探索を通す代表例は、設計書が定める2つ（反復の完了の通知の中で的中を伝える例と、探索の途中の入力の照会から的中を伝える例）を残した。
除く前のテストが見つけられた誤りは、「変異による検出力の確認」節と「差分のレビューを受けた追加の修正」節の表のとおり、除いた後も検出される。

項目B02では、テスト専用の読み出しを使う最後の検証文を除いた。
同じ値は直前の検証文が本番の読み出しで検査しており、減点を適用しない変異は、除く前と除いた後のどちらでも検出された。

### 挙動を変えていないことの確認

`bench`の探索結果は、フェーズの開始のコミット`bc5216ad`と、本番コードの変更を終えたコミット`d3be8c07`で一致した。
照合は、αβ探索の深さ16、MCTSのノード数1、およびMCTSのノード数800（バッチの大きさ1と256）の4つの条件で行われた。
フェーズの終わりのコミット`57d6cf18`は、`d3be8c07`にテストだけの変更を加えたものである。

### テストと除いた項目

`cargo fmt --all --check`は成功し、`cargo nextest run -p minase-core -p minase`は2,352件を実行してすべて通った（9件は`#[ignore]`による除外）。
`crates/minase-core/src/movegen/search_captures.rs`の`fn capacity`は0件であり、`crates/minase/src/search/alphabeta/`の`read_record`と`iteration_hook`は0件である。
項目B01の確認である、`minase-core`がマージ前の検査の全構成でビルドできることは、[マージの前の検証の記録](test-audit-boundaries-merge.md)にある。

## 結論

フェーズ1は、項目B02からB06の変異の検出、除くと決めた3つの項目がソースに0件であること、および`bench`の探索結果の一致によって、設計書のフェーズの完了の条件を満たした。
