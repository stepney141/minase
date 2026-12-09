# cargo-mutantsの動作、所要時間、および継続的インテグレーション（CI）での費用（フェーズ0）

## 目的

[cargo-mutantsで変更の差分に変異を入れ、生き残った変異でCIを失敗させる設計書](../../plans/archived/mutation-testing-gate.md)のフェーズ0として、Rust向けの変異の検査の道具cargo-mutantsを、中将棋のエンジンminaseの過去の変更に当てたときの動作と所要時間を測る。
変異は、比較演算子の取り替えや関数の戻り値の差し替えのように、コードへ一時的に入れる小さな誤りである。cargo-mutantsは変異を1つずつ入れてテストを実行し、どのテストも失敗しなかった変異を、生き残った変異（missed）として報告する。
測るのは、設計書の「フェーズ0で測るもの」節の7項目である。過去の6種類の変更での候補の数と結果、ビルドの最適化の水準による時間の差、作業ツリーの取り出し方、テストの範囲をワークスペースの全体へ広げたときの差、`minase`の2つの構成の差、固定した版の終了コード、およびmasterへのpushの差分をCIで検査するときの費用である。
設計書は、この結果から、CIのジョブの時間の上限と、pushのたびに検査するかどうかを決めると定めていた。
本マイルストーンは、この測定の後の2026年12月9日に、利用者の決定で中断した。手元の測定のうち、中断の時点で終わっていなかったものは、「結果」節に未測定と書く。

## コマンドライン

測定は2026年12月9日に行った。
cargo-mutantsは、版を27.1.0に固定して導入した。

```console
cargo install cargo-mutants --version 27.1.0 --locked --root <一時ディレクトリ>
```

測定用の設定として、対象のコミットの`Cargo.toml`と`.cargo/mutants.toml`に、次の内容を一時的に加えた。

```toml
# Cargo.toml
[profile.mutants]
inherits = "test"
debug = "none"
opt-level = 2
```

```toml
# .cargo/mutants.toml
profile = "mutants"
additional_cargo_test_args = ["--lib", "--bins", "--tests"]
```

過去の変更は、変更の終了のコミットを`git worktree add --detach`で取り出し、その親との差分を`--in-diff`に渡して、crateと構成ごとに次の形で実行した。

```console
git diff <親> <終了> -- crates/ > change.diff
RUSTFLAGS='-C target-cpu=x86-64' cargo mutants --in-place --no-shuffle --in-diff change.diff -p <crate> [--features <フィーチャ>]
```

`minase`は、既定の構成と、フィーチャ`embedded-pst-search,search-stats,tuning`を有効にした構成の2つで実行した。`embedded-pst-search`がまだないコミットでは、`search-stats,tuning`を使った。
最適化の水準の比較では、`CARGO_PROFILE_MUTANTS_OPT_LEVEL=3`で上書きした。文書のコード例（doctest）を含める比較では、`additional_cargo_test_args`の行を外した。
ビルドは6並列、テストは6スレッドに抑え、`nice -n 19`の下で実行した。

CIの測定は、使い捨てのブランチ`mutation-testing-gate-phase0-ci`に足した一時的なジョブで行った。ジョブの定義は[ci-workflow.patch](mutation-testing-gate-phase0/ci-workflow.patch)にある。候補は、番号を分割数で割った余りで分割に振り分け、分割ごとに別のジョブで検査する。ジョブは、指定した分割の番号の候補だけを、`minase-core`、`minase`の2つの構成、および`minase-trainer`の順に検査する。

```console
gh workflow run ci.yml --ref mutation-testing-gate-phase0-ci -f cache=false -f shards=<分割数> -f shard_matrix='<分割の番号の配列>' -f opt_matrix='<最適化の水準の配列>'
```

集計の前の表、候補ごとの時間、および実行したスクリプトの名前は、測定の作業の報告[working-report.txt](mutation-testing-gate-phase0/working-report.txt)と[ci-calibration-analysis.txt](mutation-testing-gate-phase0/ci-calibration-analysis.txt)に残した。この2つは作業中の覚え書きであり、本書の記述と食い違う場合は本書が正しい。

## エンジン

基準は、ブランチ`mutation-testing-gate`のコミット`9980d295`（この時点のmasterと同じ）である。リポジトリは3つのcrateから成る。規則と合法手生成のライブラリ`minase-core`、それに依存するエンジン`minase`、および両方に依存する評価関数の学習器`minase-trainer`である。本書で「下流」と書くときは、依存する側のcrateを指す。
過去の変更として、次の6つのコミットを選んだ。それぞれ、設計書が挙げた6種類の変更の、最近の例である。

| 種類 | コミット | 件名 |
|---|---|---|
| `minase-core`の入力の検査 | `a9932769` | `refactor(position)!: derive the lion-capturer promotion from the board` |
| 探索の契約 | `1983b463` | `refactor(search): summarize the worker outcomes in one function` |
| 方策だけの変更 | `2b4bbbcb` | `feat(search): apply the nnue-gen3-search-retune SPSA values` |
| フィーチャ限定のコード | `1fd0397d` | `feat(search): add the embedded PST and FM as a search evaluation source for the local session` |
| 学習器 | `afdc36fb` | `fix(trainer): drop the tail batch of each epoch in NNUE training` |
| テストだけの変更 | `6fed67d5` | `test(search): check every history entry and the carried pawn history` |

CIの測定の対象は、masterへの過去のpushのうち、候補の数が最も多かった範囲（`ffb2de4e`から`32c5008d`まで）である。
対局はしていないので、対局に使う規則の組（規則セット）は関係しない。

## 環境

手元の測定には、作業用の計算機（Intel Core Ultra 7 265KF、20コア20スレッド）、rustc 1.100.0（`0ef1bc386` 2026-11-09）を使った。同じ計算機でほかの設計書のビルドとテストが並行していたので、手元の所要時間は参考の値である。
CIの測定は、GitHubが提供する`ubuntu-latest`のランナー（ジョブを実行する計算機、論理CPUは4個）で、キャッシュを使わずに行った。

## 結果

### 過去の変更での候補と結果

「候補」は差分の中に作れた変異の数である。「caught」はテストが失敗して見つかった変異、「missed」はどのテストも失敗せずに生き残った変異、「timeout」はテストが時間の上限までに終わらなかった変異、「unviable」は変異を入れるとコンパイルできなかった候補である。時間の単位は秒であり、「全体」はbaseline（変異のない状態のビルドとテスト）を含む。
過去のコミットのテストで判定しているので、この表は現在のテストの検出力を示さない。

| コミット | crateと構成 | 候補 | caught | missed | timeout | unviable | 全体 |
|---|---|---:|---:|---:|---:|---:|---:|
| `a9932769` | `minase-core` | 34 | 20 | 8 | 0 | 6 | 251 |
| `a9932769` | `minase`（既定） | 18 | 12 | 2 | 2 | 2 | 1,995 |
| `a9932769` | `minase`（フィーチャ） | 18 | 12 | 2 | 2 | 2 | 2,179以上 |
| `a9932769` | `minase-trainer` | 10 | 6 | 0 | 0 | 4 | 229 |
| `1983b463` | `minase`（既定） | 12 | 9 | 1 | 0 | 2 | 729 |
| `1983b463` | `minase`（フィーチャ） | 12 | 9 | 1 | 0 | 2 | 727 |
| `1fd0397d` | `minase`（既定） | 66 | 20 | 8 | 4 | 6 | 未測定（38件まで実行、2,124秒以上） |
| `1fd0397d` | `minase`（フィーチャ） | 66 | 未測定 | 未測定 | 未測定 | 未測定 | 未測定 |
| `afdc36fb` | `minase-trainer` | 16 | 12 | 1 | 1 | 2 | 1,251以上 |

表にないcrateと構成の組は、候補が0件だった。方策だけの変更`2b4bbbcb`とテストだけの変更`6fed67d5`は、どのcrateでも候補が0件で、検査は1秒未満で成功した。
`minase`の候補1件あたりの時間は、ビルドが17〜40秒、テストが24〜56秒（どちらも中央値）だった。

### 時間切れになった候補

cargo-mutantsがtimeoutと分類した候補のうち、`minase`の8件（`a9932769`の2件が2つの構成で4件、`1fd0397d`の4件）では、テストは192〜281件が失敗（`FAILED`）を出していた。つまりテストは変異を見つけていた。
それでも検査が時間切れになったのは、どの候補でも、`search::alphabeta::tests::ponder::ponder_team_adopts_completed_auxiliary_result_after_main_recheck`が終わらなかったからである。このテストは、評価関数の特徴の計算や差分更新を壊す変異のもとで、失敗せずに止まらなくなる。
`minase-trainer`の1件（`Session::advance`の戻り値を`Ok(true)`に替える変異）では、失敗を出したテストはなく、`nnue::simple::tests::cpu_loop_records_three_files_exports_and_resumes_with_larger_budget`が終わらなかった。

### 最適化の水準と作業ツリーの取り出し方

手元の1候補の比較では、`minase`（既定）の全体の時間は、最適化の水準2で110秒、水準3で140秒だった。CIの同じ分割どうしの比較（後述）でも、水準2のほうが0.4〜4.4%速かった。
作業ツリーを`git worktree`で取り出して`--in-place`で実行する方式では、`minase`の2つの構成ともbaselineが成功した。cargo-mutantsの既定の複製の方式では、baselineが失敗した（終了コード4）。`minase`のテストに、Gitの作業ツリーの中で実行されることを前提にするもの（統合テスト`lishogi_validation`と`match_runner`、および実行ファイルの単体テストの一部）があるからである。
cargo-mutants 27.1.0は、`--in-place`と`--jobs`の併用を拒否した。

### テストの範囲をワークスペースの全体へ広げた場合

`a9932769`の`minase-core`で生き残った8件を、`--test-workspace=true`で試した。
既定の設定では、時間の上限が`minase-core`のbaselineのテストの時間（2〜3秒）から自動で20秒に決まり、8件すべてがtimeoutに分類された。`minase`のテストの時間が上限に反映されないからである。
上限を`--timeout 180`と明示すると、8件のうち5件がcaughtになり、3件がmissedのままだった。doctestを含めても、この結果は変わらなかった。
caughtになった5件は、どれも、同じコミットの`minase`のテストが、変異のない状態で成功し、変異を入れると失敗することを、個別に実行して確かめた。

| 変異 | 見つけた`minase`のテスト |
|---|---|
| `lion_trigger.rs`の`Position::lion_capturer_promoted_to_lion`の戻り値を`true`に替える | `training::records::tests::no_search_round_trips_header_game_and_entries_in_v3` |
| 同じ関数の`&&`を`\|\|`に替える（2か所） | 統合テスト`records`の`lion_capture_state_round_trips` |
| `test_util.rs`の`reflect_ranks_and_swap_colors`の`-`を`+`または`/`に替える（2件） | `eval::features::tests::white_features_match_rank_reflection_with_colors_swapped` |

missedのままだった3件は、`lion_trigger.rs`の`Position::set_lion_capture`の`^`を`|`に替える変異と、`zobrist.rs`の`ZobristKeys::lion_trigger_state`の`^`を`|`または`&`に替える変異である。
獅子を取った駒の成りを導く関数の3件の変異は、当時の`minase-core`のテストでは見つからず、下流の`minase`の教師データの記録のテストでだけ見つかった。

### `minase`の2つの構成の差

2つの構成の両方で結果が出た30件（`a9932769`の18件と`1983b463`の12件）では、構成によって結果が分かれた候補は0件だった。残る66件（`1fd0397d`）は、フィーチャを有効にした構成が未測定である。

### 固定した版の終了コード、出力、およびビルドの設定

小さなcrateで、cargo-mutants 27.1.0の終了コードを確かめた。

| 状況 | 終了コード | 出力のディレクトリ`mutants.out` |
|---|---:|---|
| 生き残った変異がある（missed） | 2 | 作られる |
| 時間切れの候補がある（timeout） | 3 | 作られる |
| 変異のない状態のテストが失敗する（baselineの失敗） | 4 | 作られる |
| 候補が0件 | 0 | 作られない |
| すべての候補がcaughtかunviable | 0 | 作られる |

開発用の依存が有効にするフィーチャ（`invariants`と`test-util`）は、変異の検査のビルドでも有効だった。環境変数`RUSTFLAGS`を外すと、リポジトリの`.cargo/config.toml`のビルドの設定が読まれた。

### masterへのpushの差分をCIで検査する費用

masterへの過去のpushの66の範囲のうち、候補が最も多かった範囲は602件だった（`minase`の2つの構成が255件ずつ、`minase-trainer`が92件、`minase-core`が0件）。
この範囲を30に分割したうちの1つの分割（22件）は、キャッシュなしで3,110秒（約52分）かかった。分割しない場合は、ジョブに付けた180分の上限を超える見込みだった。
92に分割したうちの3つの分割を、最適化の水準2と3で実行した結果は次のとおりである。どのジョブも7件を検査し、時間切れは0件だった。

| 最適化の水準 | 分割の番号 | ジョブの時間（秒） | 最大常駐メモリ（KiB） | ビルドの出力の最大 |
|---:|---:|---:|---:|---|
| 2 | 0 | 995 | 2,080,448 | 491 MB |
| 2 | 30 | 1,711 | 2,005,676 | 493 MB |
| 2 | 60 | 957 | 2,272,220 | 472 MB |
| 3 | 0 | 999 | 2,063,168 | 496 MB |
| 3 | 30 | 1,787 | 2,030,172 | 499 MB |
| 3 | 60 | 991 | 1,991,100 | 477 MB |

この実測から、最大の範囲の全体を1回検査する費用を見積もった。ジョブ1つの時間は、ジョブの準備、構成ごとのbaseline、および候補ごとのビルドとテストの時間の和とし、測っていない候補には、同じ水準と構成の候補の平均を当てた。待ち時間は、GitHubの同時実行の上限である20ジョブのもとで、ほかの仕事がないと仮定した値である。

| 最適化の水準 | 分割数 | 最長のジョブ（分） | ランナーの時間の合計（時間） | 全体が終わるまでの待ち時間（分） |
|---:|---:|---:|---:|---:|
| 2 | 30 | 53.1 | 23.1 | 92.2 |
| 2 | 60 | 37.0 | 26.2 | 86.5 |
| 2 | 92 | 28.5 | 29.6 | 97.2 |
| 3 | 30 | 55.9 | 24.1 | 96.1 |
| 3 | 60 | 39.0 | 27.2 | 90.3 |
| 3 | 92 | 29.7 | 30.6 | 100.3 |

同じ見積もりの式を、実測した30分割の1つの分割に当てると2,840秒であり、実測の3,110秒より270秒短かった。見積もりは、実測より短く出る場合がある。
設計書が定めた、キャッシュありとなしの3回ずつの反復は行っていない。全分割を2つの水準で6回測ると1,104ジョブ、ランナーの時間で約361時間になる見積もりだったからである。

## 結論

cargo-mutantsは、`git worktree`と`--in-place`の組み合わせで、minaseの過去の変更に対して動いた。最適化の水準は2のほうが速い。
masterへの1回のpushの検査を待つ時間は、候補が最も多かった範囲では、分割数を30、60、92のどれにしても、見積もりで86分以上になる。設計書が変異の検査に許す追加の待ち時間の上限とした60分に収まらない。
テストの範囲をcrateの中に限ると、`minase-core`の変異のうち、下流の`minase`のテストでしか見つからないものが残る。ワークスペースの全体へ広げる場合は、時間の上限を明示しなければ、見つかるはずの変異がtimeoutに分類される。
変異の検査とは別に、次の3点が分かった。評価関数の特徴の計算や差分更新が壊れると失敗せずに止まらなくなるテストが`minase`に1件あること、学習の進行の判定が壊れると止まらなくなるテストが`minase-trainer`に1件あること、および獅子を取った駒の成りを導く関数の誤りを見つけるテストが、測定したコミットの時点の`minase-core`にはなかったことである。3点目は過去のコミットでの結果であり、現在のテストでは確かめていない。
