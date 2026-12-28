# 無人で改善するループの4項目の境界の整理の検証（フェーズ6）

## 目的

[テストが判断のある段を直接検査できるように本番コードの境界を整える設計書](../../plans/archived/test-audit-boundaries.md)のフェーズ6（項目B27からB30）として、minaseを無人で改善するループの実行器（`scripts/loop/`）の変更をフェーズの開始のコミットと比べ、書き直したテストが設計書の挙げる変異を検出するか、テスト専用の引数が本番コードに残っていないか、および変更したファイルに対するテストがすべて通るかを判定する。

本記録では、テストが働くことを確かめるために本番コードへ一時的に入れる誤りを**変異**、切り出した判断の関数を本番の処理が実際に呼んで結果を使っていることを**配線**と呼ぶ。
エージェントを1回起動する単位を**セッション**、学習した枝の評価を先送りにする判定を**保留**、観測したペアから重複を許して選び直すことを繰り返して平均のばらつきを調べる方法を**再標本化**と呼ぶ。
作業の役割の呼び名（主エージェント、実装役、および差分のレビューを行う分析役）は、設計書の「前提の知識」節と「実装フェーズ」節に従う。

## コマンドライン

検証日は2026年12月28日（日本標準時）である。
コマンドは作業ツリー`data/worktrees/test-audit-boundaries`のルートで実行した。
再標本化の乱数の種は、テストに書かれた値（`seed=1`）を使う。

変更したファイルに対して[テスト運用の手引き](../../guides/testing-operations.md)が求める6本のテストを、作業機のPython 3.14.10とPython 3.11.15の両方で実行した。

```console
for py in python3 /home/stepney141/.local/share/uv/python/cpython-3.11-linux-x86_64-gnu/bin/python3.11; do
  for t in 1 2 3 5 6 7b; do "$py" scripts/loop/test_loop_phase$t.py; done
done
```

変異は、フェーズの終わりのコミットの`scripts/`を一時ディレクトリへ取り出した複製に`sed`で1つずつ入れ、複製の中のテストを実行して、失敗したテストの名前を控えた。
作業ツリーのファイルには変異を入れていない。

```console
D=$(mktemp -d); git archive HEAD scripts | tar -x -C "$D"; cd "$D"
sed -i -E '<変異の置換>' scripts/loop/<本番のファイル>
python3 scripts/loop/test_loop_phase5.py    # または test_loop_phase6.py
```

再標本化の区間の数値が変更の前後で変わらないことは、実装役が、変更をコミットする前の作業ツリーで比べた。
この時点の`HEAD`はフェーズの開始のコミットなので、`git show HEAD:scripts/loop/zero_eval.py`で取り出したコードが変更の前のコードであり、これと作業ツリーの変更の後のコードに同じ入力を与えた。

テスト専用の引数が残っていないことは、次のコマンドで数えた。

```console
grep -c session_runner scripts/loop/runner.py
grep -rn session_runner scripts/loop
```

## 対象

フェーズの開始のコミットは`bc5216ad18cef4c99b288920b1084235aa78d942`であり、フェーズの終わりのコミットは`2796245d94f0952904db187f0552bf0794a85973`である。
`scripts/loop/`を変更したコミットは次の4つである。

| コミット | 項目 | 変更 |
|---|---|---|
| `b306c512` | B27からB30 | `runner.py`の`LoopRunner.run`から、テスト専用の引数`session_runner`と、それによる4か所の分岐を除いた。`runner.py`に、全体の期限に達したかを返す`deadline_reached`と、残りの時間で次の作業を始められるかを返す`can_start_work`を切り出し、`session.py`に、セッションの時間の上限に達したかを返す`session_time_limit_reached`を切り出した。`zero_eval.py`に、集計の値と閾値から保留と理由を返す`fixed_eval_hold`、再標本化した平均の列を作る`bootstrap_means`、および線形の補間で分位点を求める`interpolated_quantile`を切り出し、再標本化の区間の両端を小数12桁の値で固定していたテストを除いた。 |
| `2d82e07e` | B28、B29 | 切り出した判断の配線を確かめる代表例を3つ足した。本番コードは変えていない。 |
| `db2f9024` | B28、B30 | 必要な時間を選ぶ処理を、`session_start_required_seconds`と`new_audit_required_seconds`として切り出した。監査の実行中に期限に達して中断し、延長の後に同じ乱数の種で再開するテストを復元した。 |
| `2796245d` | B30 | 再標本化の区間を、再標本化した平均の列の両端の順位から独立に求めた値と比べるテストを足した。本番コードは変えていない。 |

項目B30は、設計書の決定Aについて利用者が2026年12月28日に選んだ選択肢(1)に従う。
つまり、分位点の補間の方法と再標本化の反復の数を契約とし、乱数の列は契約にしない。

無人で改善するループの実行器が、保存済みの値を読まずに再標本化の区間を計算し直している箇所（`scripts/loop/training.py`）は、設計書の適用範囲の外であり、変えていない。

## 環境

検証は作業機`whitebase`で実行した。
CPUは1ソケット、物理20コア、論理20コアのIntel Core Ultra 7 265KFであり、物理メモリは約30 GiBである。
Pythonの処理系には、作業機の既定であるPython 3.14.10と、継続的インテグレーションの実行環境に揃えたPython 3.11.15を用いた。

同じ作業機では、無人で改善するループの実行`run-02`が動いており、その評価の対局（探索のノード数で制限する対局、同時対局数4）が検証の間も続いた。
本作業のほかのフェーズのビルドとテストも並行して動いており、負荷平均は20から34であった。
本フェーズのテストは結果が負荷に依存しない。
`run-02`は主ブランチ`master`の作業ツリーから動いており、本フェーズの変更は作業ブランチの作業ツリーにだけあるので、実行中のループには影響しない。

## 結果

### 変異による検出力の確認

設計書が挙げる7つの変異は、フェーズの終わりのコミットで主エージェントが入れ、すべて検証文の不一致で検出された。
括弧の中は、失敗した事例である。

| 項目 | 入れた変異 | 失敗したテスト |
|---|---|---|
| B28 | 残りがちょうど0のときを期限の前として扱う（`<= 0`を`< 0`にする） | `test_run_deadline_is_reached_at_zero_remaining_seconds`（残り0） |
| B28 | 残りがちょうど必要な時間のときを始められないとして扱う（`>=`を`>`にする） | `test_next_work_can_start_when_remaining_time_equals_required_time`（差0の4事例） |
| B29 | 破棄されたペアの割合がちょうど5%のときを保留にする | `test_fixed_eval_allows_up_to_five_percent_discarded`（破棄5）、`test_fixed_eval_reports_the_highest_priority_hold_reason` |
| B29 | 得点率がちょうど10%のときを保留にする | `test_fixed_eval_includes_ten_percent_score_rate`（400点中40点） |
| B29 | 得点率がちょうど90%のときを保留にする | `test_fixed_eval_includes_ninety_percent_score_rate`（400点中360点） |
| B30 | 線形の補間を、近いほうの値を採る方法に替える | `test_quantile_linearly_interpolates_between_adjacent_values`、`test_paired_bootstrap_interval_uses_tail_ranks_of_resampled_means` |
| B30 | 既定の反復の数を10,000から9,999に変える | `test_bootstrap_produces_one_mean_per_replicate` |

設計書が挙げる変異のほかに、主エージェントと差分のレビューが選んだ次の変異を確かめた。
最初に生存した変異は、テストを足した後に入れ直して検出を確かめた。

| 項目 | 入れた変異 | 結果 |
|---|---|---|
| B28 | セッションの時間の上限で、残りがちょうど0のときを上限の前として扱う | 検出（`test_session_time_limit_is_reached_at_zero_remaining_seconds`） |
| B28 | `LoopRunner._expired`が常に偽を返す | 最初は生存、テストの追加の後に検出（`test_past_deadline_interrupts_run_with_pending_proposal`） |
| B28 | 完了のときの監査の群と1件ごとの時間の判定を、それぞれ常に真にする | 最初は生存、テストの追加の後に検出（`test_past_deadline_skips_unstarted_audits_on_completion`） |
| B28 | 期限に達して止めた監査を、中断として扱わない | 検出（復元した`test_audit_deadline_expiry_after_start_interrupts_and_preserves_seed_for_resume`） |
| B28 | 2件1組の監査のうち開始のコミットの側（`audit-hachu-start`）が保存済みでも、残りの1件に2件分の2時間を求める | 検出（`test_saved_hachu_start_leaves_a_one_hour_requirement_for_hachu_head`） |
| B28 | セッションの開始のときに、監査の時間を確保しない | 検出（`test_starting_a_session_reserves_time_for_audits_due_after_adoptions`） |
| B29 | 異常な終局の有無の判定を除く | 検出（`test_fixed_eval_reports_the_highest_priority_hold_reason`） |
| B29 | `inspect_fixed_eval`が`fixed_eval_hold`の結果を使わない | 最初は生存、テストの追加の後に検出（`test_fixed_eval_marks_saved_matches_with_excess_discards_as_held`） |
| B30 | 再標本化の実際の回数を1回減らす | 検出（`test_bootstrap_produces_one_mean_per_replicate`） |
| B30 | 再標本化した平均の列を整列しない | 最初は生存、テストの追加の後に検出（`test_paired_bootstrap_interval_uses_tail_ranks_of_resampled_means`） |
| B30 | 区間の下端と上端の分位点を入れ替える | 検出（同上と`test_paired_bootstrap_interval_shifts_with_all_differences`） |
| B30 | 再標本化せずに、元の標本の平均を反復の数だけ返す | 検出（`test_paired_bootstrap_interval_shifts_with_all_differences`） |

このうち、主エージェントが入れたのは、セッションの時間の上限、`_expired`、異常な終局、`fixed_eval_hold`の結果、および再標本化の回数の5つであり、残りは実装役が一時的な複製に入れて報告した。

### テストを削った項目の検出力

フェーズの最初の実装では、日付と時刻を返す時計を差し替えていたテスト4件を除き、切り出した関数の境界の値の検査へ置き換えた。
差分のレビューでは、この置き換えによって、監査の実行中に期限に達したときの中断と再開、および必要な時間の選び方の誤りを見つけられなくなったという指摘を受けた。
指摘を採り、前者は元のテストを復元し、後者は必要な時間を選ぶ処理を関数として切り出して値で検査した。
復元したテストは、監査のプロセスが準備を終えたことを合図に時刻を進めるので、処理が時計を読んだ回数には頼らない。

項目B30では、小数12桁の値を固定するテストを除いた。
除く前のテストが見つけられた誤りのうち、補間の方法、反復の数、整列の欠落、両端の入れ替え、および再標本化の欠落は、上の表のとおり除いた後も検出される。
乱数の抽出を1つずらす誤りは、利用者の決定のとおり乱数の列を契約にしないので、検出の対象にしていない。

### 挙動を変えていないことの確認

再標本化の区間は、変更の前のコードと変更の後のコードで、5通りの入力と3種類の区間のそれぞれについて、ペアの数、平均、下限、および上限がビット単位で一致した。
この比較は実装役がPython 3.14.10とPython 3.11.15の両方で行って報告した。
主エージェントは、`runner.py`、`session.py`、および`zero_eval.py`の差分を読み、次の2点を確かめた。
1点目は、切り出した関数の比較の演算子と式が、置き換えの前と同じであることである。
2点目は、乱数の生成器、種、抽出の関数、および呼ぶ順序が変わっていないことである。

### テストと除いた項目

6本のテストは、Python 3.14.10とPython 3.11.15の両方ですべて通った。
`scripts/loop/runner.py`の中の`session_runner`は0件であり、`scripts/loop/`の全体でも0件である。

## 結論

フェーズ6は、項目B28からB30の変異の検出、項目B27の確認（`session_runner`が0件）、および変更したファイルに対するテストの成功によって、設計書のフェーズの完了の条件を満たした。
