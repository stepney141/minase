# 方策の数値例のテストの廃止と、変異による検出の確認（フェーズ5）

## 目的

[テストの方針を既定値と機械的な検査で強制する設計書](../../plans/archived/test-policy-enforcement.md)のフェーズ5の完了の条件を確かめた結果を記録する。
フェーズ5では、αβ探索の枝刈り、手の順序づけ、および思考時間の増減のように、自己対局による棋力測定で選ぶ経験則（以下、方策）について、選んだ式と係数の計算結果を数値で固定するテストを廃止し、どの式を選んでも成り立つべき性質（以下、契約）を確かめるテストを残した。
テストごとの扱いと、検査の検出力を確かめるために実装へ一時的に入れる誤り（以下、変異）は、[フェーズ0の記録](test-policy-enforcement-phase0-policy-ledger.md)の2つの表（以下、台帳）で先に定めてある。変異は2種類ある。方策だけを変える変異は、契約を保ったまま式の形か選んだ値を変えるものであり、テストが1件も失敗してはならない。契約を破る変異は、台帳がその変異に対応づけたテスト（以下、名指しのテスト）が失敗しなければならない。
確かめるのは、台帳のテストの全件が台帳の扱いどおりになったこと、188件の変異のすべてで結果が期待どおりであること、および本番のコードが変わっていないことである。

## コマンドライン

確認は2026年12月9日から10日にかけて行った。

書き直しは、テストのファイルで4つの担当に分け、担当ごとに別の一時的な作業ツリーで行った。
最後に、4つの担当の変更をまとめた状態で、188件の変異を1つずつ当て、2つの構成でテストを実行してから戻した。変異ごとに別の作業ツリーとビルドの出力先を使い、最大4つを並列に実行した。

```console
git apply mutations/<番号>-<名前>.patch
cargo test -p minase --lib --no-run --message-format=json
cargo test -p minase --lib --features search-stats,tuning --no-run --message-format=json
<libのテストの実行ファイル> [--exact <対象のテストの名前>...]
git apply -R mutations/<番号>-<名前>.patch
```

1つ目の構成（以下、通常）は、既定のビルドの、エンジンのcrate`minase`のライブラリのテスト（libのテスト）の全件である。
2つ目の構成（以下、調整限定）は、係数をエンジンのオプションとして公開する調整ビルド（フィーチャ`search-stats,tuning`）でだけコンパイルされるテストであり、`scripts/ci/run_feature_only_tests.sh`と同じく、調整ビルドのテストの一覧から通常のビルドの一覧を引いて選んだ。
1回の実行には300秒の上限を置いた。変異のパッチは、188件のすべてが手を加えずに当たった。

変異を入れない状態では、次を実行した。

```console
cargo fmt --all --check
python scripts/ci/check_clock_exceptions.py
cargo nextest run --workspace
scripts/ci/run_feature_only_tests.sh
cargo nextest run -p minase --lib --features embedded-pst-search
```

## エンジン

対象は、ブランチ`test-policy-enforcement`のフェーズ5のコミットである。比較の基準は、フェーズ5の前のコミット`1be52dad`である。
対局による測定はしていない。

## 環境

確認に使った計算機は作業機（Intel Core Ultra 7 265KF、20コア20スレッド）であり、コンパイラはrustc 1.100.0（`0ef1bc386` 2026-11-09）、cargo-nextestは0.9.152である。
変異の実行は、上のとおり最大4つを並列に行ったので、所要時間は目安である。

## 結果

### テストの扱い

台帳のテストの表の131行（αβ探索と時間の予算のテストのうち、方策の数値例を含むもの）は、すべて、消した、数値を外した、または残したのどれかになった。台帳の扱いに従えなかった行はない。
台帳が判断を要するとした`refutation_penalty_requires_previous_node_move_count`は、[仕分けの一覧](../../audits/test-policy-enforcement-2026-12-04/policy-pinning-tests.md)に従って消した。
`cargo nextest list -p minase --lib`のテストの名前は、フェーズ5の前後で次のように変わった。

| 構成 | 前 | 後 | 削除 | 追加 | 改名 |
|---|---:|---:|---:|---:|---:|
| 既定のビルド | 1,160 | 1,128 | 41 | 9 | 24 |
| 調整ビルド | 1,221 | 1,186 | 42 | 7 | 24 |

名前の一覧は[test-names.diff](test-policy-enforcement-phase5-policy-tests/test-names.diff)にある。
既定のビルドの追加9件のうち2件は、探索の窓を探索が失敗した側へ動かすことを確かめる`root.rs`のテストであり、最後の幅の数値の検査と係数の固定を外して、調整ビルドでだけコンパイルされるテストから、既定のビルドのテストへ移したものである。
残りの7件は、消したテストだけが守っていた契約を移した検査と、新しく足した検査である。

| 足したテスト | 守る契約 |
|---|---|
| `late_move::late_move_limit_stays_positive_at_maximum_supported_coefficients` | late move pruning（後のほうの静かな手を省く枝刈り）の上限の式が、係数の範囲の端でも桁あふれせずに正の値を返す |
| `pruning::lmr_correction_adjustment_is_nonnegative_and_symmetric` | 負の補正量を、正の補正量と同じ正の調整として扱う |
| `pruning::qsearch_see_floor_does_not_allow_a_loss_at_zero_margin` | 静止探索の駒交換の評価の余裕が0なら、損を許さない |
| `pruning::quiet_see_margin_does_not_allow_loss_at_nonpositive_depth` | 正でない深さの静かな手に、駒交換の評価の余裕を与えない |
| `pruning::seek_mate_null_move_reduction_only_changes_seek_mate_mode` | 詰みを探す探索でないときは、null move（手番を渡して探索を省けるかを試す枝刈り）で減らす深さを変えない |
| `root::initial_aspiration_delta_is_symmetric_for_signed_score` | 探索の窓の初期の幅が、評価値の符号について対称である |
| `time::best_move_stability_uses_previous_search_reduction` | 前の探索から渡された思考時間の短縮率が、次の探索の時間に反映される |

調整ビルドで子プロセスを起動して走らせる27個のシナリオは、27個のまま残した。13個から式の数値例を外し、14個は台帳どおり残した。数値を外したシナリオは、係数を変えた2つの実行の結果を比べる形か、契約の検査にした。

台帳にない次の5件は、契約を確かめるテストだが、入力が現在の方策の値に依存していたので、契約を保ったまま入力を直した。

| テスト | 直し方 |
|---|---|
| `correction_root_updates_only_after_completed_search` | 子の置換表の評価値と根の評価値に十分な差を持たせ、根の学習済みの値を直接設定する |
| `post_lmr_continuation_bonus_requires_alpha_improvement` | 最初の値を静止探索の置換表から与える |
| `iir_tt_cutoff_uses_requested_depth_before_reduction` | 浅い置換表の記録を使わずに子を展開することを確かめ、保存される深さを固定しない |
| `article_31_r1_search_can_switch_to_a_quiet_move_inside_the_tree` | 根を固定の深さの全幅の窓で1回だけ探索する。規則書（`docs/rules/chu-shogi.md`）第31条の千日手の規則R1の裁定は変えていない |
| `zero_window_tt_child_probe_uses_child_ply_and_checks_upper_bound` | 子の置換表の照会を始める深さではなく、十分に深い節を使う |

### 変異

変異ごとの結果は[mutation-results.tsv](test-policy-enforcement-phase5-policy-tests/mutation-results.tsv)にある。188件を2つの構成で実行した376行のすべてが、期待どおりだった。変異の番号は、方策だけを変えるものが01〜73、契約を破るものが101〜215である。

| 変異の種類 | 件数 | 期待 | 結果 |
|---|---:|---|---|
| 方策だけを変える | 73 | 通常と調整限定のどちらでも、テストが1件も失敗しない | 73件とも、どちらの構成でも失敗0件 |
| 契約を破る | 115 | 名指しのテストが失敗する | 115件とも、名指しのテストが失敗した |

契約を破る115件のうち、名指しのテストが通常の構成にあるものは83件、調整限定の構成にあるものは37件であり、5件は両方にある。名指しのテストがある120通りのすべてで、そのテストが失敗した。
フェーズ0の時点のテストが見逃していた6件の契約の違反（変異101、125、138、156、171、196）は、名指しのテストが検出するようになった。
1回の実行の時間は、最大で56秒だった。

変異の実行の途中で、次の4点が見つかり、直した。

- 変異108（置換表の境界の向きを逆にする）と変異127（履歴の値の上限を保つ項を消す）では、名指しのテストは失敗したが、別のテストが終わらなくなり、実行の全体が300秒の上限に達した。108では、`zero_window_tt_cutoff_skips_child_check_without_legal_move_or_with_mate`が深い探索に入った。打ち切りを逃した場合にだけ子の局面を反復へ導く履歴を与えて直した。127では、`ponder_team_adopts_completed_auxiliary_result_after_main_recheck`の補助のワーカーが探索の中でパニックしたときに、主のワーカーが待ち合わせを抜けられなかった。テストの中の主のワーカーが、補助のワーカーの完了か停止を期限つきで待つ形に直した。どちらの修正もテストのコードだけを変えている。
- 変異189（減らした深さの探索の後の全幅の再探索を省く）では、調整限定のシナリオ`m5 root lmr`が失敗しなかった。元の局面では、再探索の前の値が窓の下端に等しく、全幅の再探索へ進まなかったからである。値が窓の内側に来るように入力を直した。
- 変異160（捕獲の手を、静かな手の数に数える）について、台帳は2つのシナリオを名指ししていたが、`lmp zero limit`は単独では失敗しない。上限が0のときは、捕獲を数えても、静かな手に残る枠が変わらないからである。もう1つのシナリオ`fixed shallow pruning behavior`が検出するので、台帳の名指しのほうを誤りとした。

### 変異を入れない状態の検査と、本番のコード

`cargo fmt`は成功した。`check_clock_exceptions.py`が行う、4つの構成（ワークスペースの全ターゲット、ライブラリと実行ファイルだけ、フィーチャ`search-stats,tuning`、およびフィーチャ`embedded-pst-search`）のclippyと、時計を読む操作と待つ操作の例外の一覧との照合も成功した。
`cargo nextest run --workspace`は2,115件、調整ビルドでだけコンパイルされるテストは59件、フィーチャ`embedded-pst-search`を有効にしたテストは1,130件が成功し、失敗はなかった。
`1be52dad`からの`crates/`の差分は、テスト用の子モジュールの中だけにある。`tests/`の下と`tests.rs`のほかに変更があるのは`alphabeta/correction.rs`の1ファイルであり、その変更はすべて`#[cfg(test)] mod tests`の中にある。

## 結論

フェーズ5の完了の条件を満たした。台帳のテストの全件が台帳の扱いどおりになり、方策だけを変える73件の変異ではテストが1件も失敗せず、契約を破る115件の変異では名指しのテストが失敗した。
4つの担当の作業報告は、[枝刈りと探索](test-policy-enforcement-phase5-policy-tests/working-report-pruning.txt)、[根の探索と時間管理](test-policy-enforcement-phase5-policy-tests/working-report-roottime.txt)、[履歴と反復](test-policy-enforcement-phase5-policy-tests/working-report-history.txt)、および[調整ビルドと全体の確認](test-policy-enforcement-phase5-policy-tests/working-report-tuning.txt)にある。
