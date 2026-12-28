# 教師データの生成の4項目の境界の整理の検証（フェーズ3）

## 目的

[テストが判断のある段を直接検査できるように本番コードの境界を整える設計書](../../plans/archived/test-audit-boundaries.md)のフェーズ3（項目B14からB17）として、自己対局で教師データを生成するコマンド（`crates/minase/src/bin/minase/selfplay_gen/`）の変更をフェーズの開始のコミットと比べ、書き直したテストが設計書の挙げる変異を検出するか、同じ条件で生成した教師データと要約が変更の前後で一致するか、および項目B15の変異でその比較が食い違うかを判定する。

本記録では、テストが働くことを確かめるために本番コードへ一時的に入れる誤りを**変異**と呼ぶ。
評価関数の学習に使う局面と評価値の記録を**教師データ**、生成の途中の単位を**塊**、自己対局で一部の局面だけを深く探索する設定を**間引き**、探索の結果を局面ごとに覚える表を**置換表**、過去の探索で良かった手を覚える表を**履歴の表**と呼ぶ。
作業の役割の呼び名（主エージェント、実装役、および差分のレビューを行う分析役）は、設計書の「前提の知識」節と「実装フェーズ」節に従う。

## コマンドライン

検証日は2026年12月28日（日本標準時）である。
特に断らない限り、コマンドは作業ツリー`data/worktrees/test-audit-boundaries`のルートで実行した。
`cargo`のコマンドには`nice -n 19`と、メモリの上限をかけるラッパーコマンド`compute`を付けた。

フェーズの変更に関わるテストは、次のコマンドで実行した。

```console
cargo fmt --all --check
cargo nextest run -p minase -j 8 --status-level fail
```

教師データの比較では、フェーズの開始のコミット`6cb47d3b`を別の作業ツリーへ取り出してビルドした実行ファイルと、変更の後の実行ファイルのそれぞれで、次の2つの条件の生成を行った。
固定の評価ネットは`crates/minase/nets/test-layer-stack.bin`である。

```console
# 条件1：1局
minase data selfplay generate --eval-file crates/minase/nets/test-layer-stack.bin \
  --output-dir <出力先> --chunk-games 1 --games 1 --seed 10000 --nodes 256 \
  --random-moves 0 --max-ply 650 --hash-mb 1 --concurrency 1 \
  --allow-dirty --record-one-in 4 --cheap-nodes 8

# 条件2：8局、塊は2局ごと、同時に2局
minase data selfplay generate --eval-file crates/minase/nets/test-layer-stack.bin \
  --output-dir <出力先> --chunk-games 2 --games 8 --seed 20000 --nodes 256 \
  --random-moves 0 --max-ply 650 --hash-mb 1 --concurrency 2 \
  --allow-dirty --record-one-in 4 --cheap-nodes 8
```

教師データのファイル`teacher.mnsd`は、ヘッダにある生成のコミットの40バイト（40バイト目から79バイト目）を除いたバイト列を比べた。
要約は、コミットの行と、実測の時間と速度の3行（`elapsed_seconds`、`searched_positions_per_second`、および`recorded_positions_per_second`）を除いた全行を`diff`で比べた。
開始局面の候補の棄却の数は、要約の`rejected_openings`の行で確かめた。

変異は、対象のコミットを`/tmp`の下の別の作業ツリーへ取り出して、項目に応じた方法で確かめた。
項目B15の変異は、`selfplay_gen/play.rs`に1つずつ入れてビルドした実行ファイルで、上の2つの条件の教師データと要約の比較を行って確かめた。
ほかの項目の変異は、次の形のコマンドで確かめた。

```console
cargo nextest run -p minase -j 6 --no-fail-fast \
  --config 'profile.dev.package.minase.opt-level=0' \
  --bin minase --test selfplay_generation -E 'test(/<対象の正規表現>/)'
```

## 対象

フェーズの開始のコミットは`6cb47d3b16e63562285b57407afa29882915798e`であり、フェーズの終わりのコミットは`295d817c52ee11f1709828a1bd6c83a33604ce2d`である。
開始のコミットと終わりのコミットの間には、フェーズ2とフェーズ4のコミットも入っているが、`selfplay_gen/`と`crates/minase/tests/selfplay_generation.rs`を変更したのは次の3つだけである。

| コミット | 項目 | 変更 |
|---|---|---|
| `c9fb6706` | B14からB17 | 4項目の本番コードの境界を整え、テストを書き直した。 |
| `7c6828bd` | B14、B16 | 差分のレビューの指摘を受けて、テストを強めた。本番コードは変えていない。 |
| `295d817c` | B17 | 再開のテストに、今回の起動で生成した分の統計の検証を足した。本番コードは変えていない。 |

`c9fb6706`の本番コードの変更は次の4つである。

- B14：間引きの2つの引数（記録の間隔と、安い探索の予算）と通常の探索のノード数から設定を作る`sparse_search`と、3つの列挙子を持つ`SparseSearchError`を置いた（`generate.rs`）。片方だけの指定、記録の間隔の下限の違反、および安い探索の予算の違反を区別する。診断の文言は変えていない。
- B15：探索を差し替えるための関数の引数を、探索の種類、局面の写し、および探索の制限だけにした（`play.rs`）。置換表と履歴の表は、実際の探索を呼ぶ側が持ち、開始局面の候補の探索のたびに消す。採用した候補の探索から通常の探索へ、および通常の探索どうしでは、表を持ち越す。
- B16：確定済みの塊が全部そろっているかの判定を、塊を検査して1つの教師データへ組み立て直す関数`assemble_committed_chunks`の先頭へ移した（`output.rs`）。この関数は評価ネットを受け取らない。テスト専用の補助関数`reassemble_fixture`を除いた。
- B17：要約の出力を、出力先を受け取る`RunReport::write_summary`にした（`output.rs`）。本番は標準出力を渡す。

切り出した関数と型は、どれも非公開か、親のモジュールに限った可視性である。

## 環境

検証は作業機`whitebase`で実行した。
CPUは1ソケット、物理20コア、論理20コアのIntel Core Ultra 7 265KFであり、物理メモリは約30 GiBである。
Rustのツールチェーンには`rustc 1.101.0`とテストランナー`cargo-nextest 0.9.152`を用いた。

同じ作業機では、minaseを無人で改善するループの実行`run-02`の評価の対局（同時対局数4）と、本作業のほかのフェーズのビルドとテストが並行して動いていた。
教師データの生成は探索のノード数で制限するので、結果は負荷に依存しない。

## 結果

### 教師データの比較

2つの条件のどちらでも、開始のコミットの実行ファイルとフェーズの終わりのコミットの実行ファイルが生成した教師データは、生成のコミットの40バイトを除いて一致し、要約も、除いた4行のほかは一致した。

| 条件 | 開始局面の候補の棄却 | 教師データの大きさ | 教師データ | 要約 |
|---|---|---|---|---|
| 1（1局） | 1回 | 936バイト | 一致 | 一致 |
| 2（8局） | 2回 | 7,117バイト | 一致 | 一致 |

この比較は主エージェントが行った。
実装役も条件1で同じ比較を行い、一致を報告している。

### 項目B15の変異

項目B15では、主エージェントがフェーズの終わりのコミットのコードへ2つの変異を1つずつ入れ、どちらでも教師データの比較が食い違った。
次の表の「表」は、置換表と履歴の表の両方を指す。

| 入れた変異 | 条件1 | 条件2 |
|---|---|---|
| 開始局面の候補ごとの表の消去を除く | 399バイト目で食い違う | 1,183バイト目で食い違う |
| 通常の探索の前にも毎回表を消し、採用の後の表の持ち越しを除く | 144バイト目で食い違い、大きさも変わる（1,055バイト） | 144バイト目で食い違い、大きさも変わる（5,703バイト） |

2つ目の変異は、採用した候補から最初の通常の探索への持ち越しに加えて、通常の探索どうしの持ち越しも除く。
実装役は、採用した候補から最初の通常の探索への持ち越しだけを除く変異も入れ、条件1の教師データが469バイト目で食い違うことを報告している。

### 変異による検出力の確認

設計書が項目B14、B16、およびB17に挙げる4つの変異は、コミット`7c6828bd`のコードへ、実装とは別に起動したエージェントが主エージェントの指示で一時的に入れ、すべてテストの検証文の不一致で検出された。
`7c6828bd`と、フェーズの終わりのコミット`295d817c`の差は、テストの検証を5行足したことだけである。

| 項目 | 入れた変異 | 失敗したテスト |
|---|---|---|
| B14 | 必須の組の片方（記録の間隔）だけの指定を受理する | `sparse_search_rejects_missing_partner_and_out_of_range_values`、`unpaired_sparse_search_option_fails_without_creating_output` |
| B14 | 記録の間隔の下限を2から1へずらす | `sparse_search_rejects_missing_partner_and_out_of_range_values` |
| B16 | 記録の途中で切れた塊を、別の原因として返す | `assembly_preserves_which_section_of_a_committed_chunk_was_truncated`、`generation_boundary_retains_committed_chunk_decode_error` |
| B17 | 今回の分の代わりに累計から速度を求める | `summary_displays_cumulative_positions_and_rates_for_only_this_run` |

設計書が挙げる変異のほかに、実装役がコミット`c9fb6706`の変更を入れた作業ツリーへ次の変異を入れ、すべて検出を報告した。

| 項目 | 入れた変異 | 失敗したテスト |
|---|---|---|
| B14 | 安い探索の予算の上限の「以上」を「より大きい」にする | `sparse_search_rejects_missing_partner_and_out_of_range_values` |
| B14 | 両方の省略を拒否する | `sparse_search_accepts_omitted_options_and_valid_paired_values` |
| B14 | コマンドが`sparse_search`のエラーを無視する | `unpaired_sparse_search_option_fails_without_creating_output` |
| B15 | 採用した候補の探索の結果を、最初の手に使わない | `opening_selection_is_reused_for_the_first_move_on_a_lottery_hit_or_miss` |
| B16 | ヘッダの一致、担当の範囲、および局数の一致の判定を、それぞれ反転する | `reassembly_rejects_header_range_and_count_errors` |
| B16 | 未確定の塊、教師データのファイルの欠落、およびJSONの破損の原因を、それぞれ取り違える | `assembly_does_not_publish_a_teacher_when_a_chunk_is_missing`、`committed_summary_without_mnsd_is_rejected`、`corrupt_config_and_chunk_summary_return_json_errors` |
| B16 | コマンドが`assemble_committed_chunks`のエラーを無視する | `generation_boundary_retains_committed_chunk_decode_error` |
| B17 | 経過の時間が0のときに、件数をそのまま速度とする | `summary_displays_cumulative_positions_and_rates_for_only_this_run` |
| B17 | 累計の欄に今回の分を表示する | `summary_displays_cumulative_positions_and_rates_for_only_this_run` |
| B17 | コマンドが要約を標準出力へ渡さない | `positive_random_move_limit_reaches_generation_and_its_report` |

### 差分のレビューを受けた追加の修正

差分のレビューは、GPT系とGemini系の2つの分析役に同じ差分を渡して行った。
2つの分析役は、本番コードに挙動を変える差分はないと判定し、テストの検出力について次の3点を指摘した。
3点とも採り、コミット`7c6828bd`と`295d817c`でテストを強めた。

- B14：統合テストを子プロセス6回から1回に絞ったときに、標準エラー出力の診断の検査がなくなり、列挙子の表示の文言を入れ替える誤りを見つけられなくなっていた。3つの列挙子の表示を着手の前の診断の文言と比べる検査を足し、代表の統合テストでも標準エラー出力を確かめるようにした。子プロセスは1回のままである。
- B16：確定済みの塊の教師データのファイルが欠けているときに、置換表を確保する前に本番の入口から原因が返ることを確かめていたテストを、非公開の関数の直接の呼び出しへ書き換えていた。置換表の大きさに確保できない値を与えて本番の入口を呼ぶ元のテストを戻した。
- B17：中断した生成を再開するときに、本番の入口が今回の起動で生成した分だけを報告の型`RunReport`へ渡すことを確かめるテストがなかった。既存の再開のテスト2件に、今回の分の統計の検証を足した。

追加の後に、実装役が次の変異を入れ、すべて検出を報告した。

| 入れた変異 | 失敗したテスト |
|---|---|
| 2つの列挙子の表示の文言を入れ替える | `sparse_search_errors_keep_the_cli_diagnostics` |
| 本番の入口が、欠落のエラーを無視して生成へ進む | `missing_committed_mnsd_fails_before_table_construction` |
| 本番の入口が、欠落を別の原因へ変える | `missing_committed_mnsd_fails_before_table_construction` |
| 今回の分の統計として累計を渡す | `resume_regenerates_only_the_missing_chunk`、`completed_chunks_skip_transposition_table_construction` |

### テスト

`cargo fmt --all --check`は成功し、`cargo nextest run -p minase`は1,966件を実行してすべて通った（1件は`#[ignore]`による除外）。

## 結論

フェーズ3は、項目B14、B16、およびB17の変異の検出、教師データと要約の一致、および項目B15の2つの変異での食い違いによって、設計書のフェーズの完了の条件を満たした。
