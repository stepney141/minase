# 学習器の7項目の境界の整理の検証（フェーズ4）

## 目的

[テストが判断のある段を直接検査できるように本番コードの境界を整える設計書](../../plans/archived/test-audit-boundaries.md)のフェーズ4（項目B18からB24）として、評価関数の学習器`minase-trainer`の変更をフェーズの開始のコミットと比べ、書き直したテストが設計書の挙げる変異を検出するか、処理が時計を読む順に合わせた時刻の列がテストに残っていないか、および固定の乱数の種で学習を行う既存の統合テストが期待値を変えずに通るかを判定する。

本記録では、テストが働くことを確かめるために本番コードへ一時的に入れる誤りを**変異**と呼ぶ。
評価関数のネットワークの2種類の構造を**LayerStack**と**Simple**、GPUの上で動く計算の関数を**カーネル**、カーネルのソースを実行のときにコンパイルするNVIDIAのライブラリを**NVRTC**、学習の途中の状態を保存したファイルを**チェックポイント**と呼ぶ。
作業の役割の呼び名（主エージェント、実装役、および差分のレビューを行う分析役）は、設計書の「前提の知識」節と「実装フェーズ」節に従う。

## コマンドライン

検証日は2026年12月28日（日本標準時）である。
特に断らない限り、コマンドは作業ツリー`data/worktrees/test-audit-boundaries`のルートで実行した。
乱数の種は、テストに書かれた値を使う。
`cargo`のコマンドには`nice -n 19`と、メモリの上限をかけるラッパーコマンド`compute`を付けた。

フェーズの変更に関わるテストは、次のコマンドで実行した。

```console
cargo fmt --all --check
cargo nextest run -p minase-trainer -j 8 --status-level fail
cargo nextest run -p minase-trainer --lib -j 8 --run-ignored only -- --exact \
    nnue::layerstack::gpu::tests::cuda_sources_compile_with_nvrtc \
    nnue::simple::gpu::tests::cuda_sources_compile_with_nvrtc
```

変異は、対象のコミットを`git worktree add --detach`で`/tmp`の下へ取り出した別の作業ツリーに1つずつ入れ、ビルドの出力先を`CARGO_TARGET_DIR`で`/tmp`の下へ向けて、次のコマンドで確かめた。
項目B20のほかの変異は、既定の最適化の1つ目のコマンドか、ビルドを速くするために最適化を切った2つ目のコマンドで確かめ、項目B20の変異は3つ目のコマンドで確かめた。

```console
cargo nextest run -p minase-trainer -j 6 --no-fail-fast
cargo nextest run -p minase-trainer -j 6 --no-fail-fast \
  --config 'profile.dev.package.minase-trainer.opt-level=0'
cargo nextest run -p minase-trainer -j 6 --no-fail-fast \
  --config 'profile.dev.package.minase-trainer.opt-level=0' --lib --run-ignored only -- --exact \
    nnue::layerstack::gpu::tests::cuda_sources_compile_with_nvrtc \
    nnue::simple::gpu::tests::cuda_sources_compile_with_nvrtc
```

実装役は、CUDAのライブラリがない環境の検査のスクリプトの全体を、作業機のCUDAのライブラリを見えなくした隔離の環境で実行した。

```console
bwrap --ro-bind / / --bind "$PWD" "$PWD" --tmpfs /opt/cuda \
  --ro-bind /dev/null "$(realpath /usr/lib/libcuda.so.1)" \
  --dev-bind /dev /dev --proc /proc \
  --setenv TMPDIR "$PWD/target" --unsetenv LD_LIBRARY_PATH \
  --chdir "$PWD" scripts/ci/run_cuda_environment_tests.sh
```

## 対象

フェーズの開始のコミットは`6cb47d3b16e63562285b57407afa29882915798e`であり、フェーズの終わりのコミットは`5579b84691cb5a7ba976a1692baa0290bf875e6e`である。

| コミット | 項目 | 変更 |
|---|---|---|
| `e162eae8` | B18からB24 | 7項目のテストを書き直し、そのうち5項目で本番コードとCIのスクリプトの境界を整えた。 |
| `5579b846` | B18、B19、B23 | 差分のレビューの指摘を受けて、テストを強めた。本番コードは変えていない。 |

`e162eae8`の本番コードとCIのスクリプトの変更は次の5つである。
項目B21とB24は本番コードを変えていない。

- B18：GPUとCPUの計算の一致を確かめるコマンドの許容差の判定と誤差の集計を、共有の型`Equivalence`のメソッド`compare`にまとめ、2つの構造のコマンドが使うようにした（`nnue/gpu/mod.rs`）。許容差の定数`ATOL`と`RTOL`も同じ場所へ移した。
- B19：逆伝播と最適化のそれぞれの区間を測って計測の欄へ入れる処理を、区間ごとのクロージャを受け取る`Timing::measure_cpu`にし、2つの構造が使うようにした（`nnue/bench.rs`）。バッチの供給の時間を測る処理を、構築と更新のクロージャを受け取る`measure_batches`にした（`nnue/train/supply.rs`）。
- B20：2つの構造の実際のカーネルのコンパイルのテストを、理由を書いた`#[ignore]`付きの`cuda_sources_compile_with_nvrtc`にし、`scripts/ci/run_cuda_environment_tests.sh`が、NVRTCだけを足した状態で名前を指定して実行するようにした。NVRTCがない環境では、コンパイルが失敗することを確かめて合格する、という分岐を除いた。
- B22：何件目で期限を確かめるかを返す`checks_epoch_deadline`と、記録の列と期限の判定を受け取る`SpillStore::epoch_from`を切り出した（`data/spill.rs`）。ファイルの作成と読み取りの順序は変えていない。
- B23：チェックポイントの読み込みの失敗に、設定の必須の欄の欠落の3つ（`MissingSettings`、`MissingInputs`、`MissingPreprocessing`）、配列の型や形の不一致の2つ（`CheckpointMetadataShape`、`CheckpointArrayShape`）、およびモデルの種別の不一致（`CheckpointKindMismatch`）の列挙子を置いた（`nn/mod.rs`）。診断のコマンドが対応していない形式を拒否する原因に`UnsupportedFloatCheckpoint`を置いた（`diagnostics/network.rs`）。診断の文言は変えていない。

項目B23の列挙子の追加には、コミットの件名に付ける互換性を壊す変更の印を付けないと、主エージェントが判断した。
`minase_trainer::nn::Error`は公開の列挙型なので、列挙子の追加によって、この型を網羅して分岐するcrateの外のコードは追従が要る。
しかし、`minase-trainer`は公開しない開発用の道具であり（`publish = false`）、ワークスペースの中にこの型を網羅して分岐するコードはない。
`CONTRIBUTING.md`が互換性の対象とするのはUSIのオプション、エンジンの起動引数、規則コード、およびライブラリの公開のAPIであり、設計書が印を求めるのも、項目の削除と、引数、型、または名前の変更に限られる。

## 環境

検証は作業機`whitebase`で実行した。
CPUは1ソケット、物理20コア、論理20コアのIntel Core Ultra 7 265KFであり、物理メモリは約30 GiBである。
GPUはNVIDIA GeForce RTX 3060 Ti（ドライバの版は620.85.02）であり、作業機にはCUDAのドライバとNVRTCが導入されている。
Rustのツールチェーンには`rustc 1.101.0`とテストランナー`cargo-nextest 0.9.152`を用いた。

同じ作業機では、minaseを無人で改善するループの実行`run-02`の評価の対局（同時対局数4）と、本作業のほかのフェーズのビルドとテストが並行して動いていた。
本フェーズが判定する変異の検出とテストの合否は、作業機の負荷に依存しない。
ただし、変異の確認では、最適化を切ったビルドと負荷が重なり、変異と関係のないテスト1件（`cpu_resume_around_and_inside_epoch_is_bit_identical_with_changed_budgets`）が、テスト1件ごとの時間の上限である120秒で打ち切られた。
この打ち切りは検出に数えず、同じ変異を既定の最適化で実行し直した。

## 結果

### 変異による検出力の確認

設計書が挙げる14個の変異は、テストを強めた後の状態で確かめ直すために、フェーズ1から4までの変更を含むコミット`7c6828bd`のコードへ、実装とは別に起動したエージェントが主エージェントの指示で一時的に入れ、すべて検出された。
`7c6828bd`の`crates/minase-trainer/`は、フェーズの終わりのコミット`5579b846`と同じ内容である。
項目B20の2つの変異は、Rustのビルドが通った後に、該当する構造のテストだけがNVRTCのコンパイルのエラーで失敗した。

| 項目 | 入れた変異 | 失敗したテスト |
|---|---|---|
| B18 | 許容差から相対の項を除き、絶対の誤差だけで判定する | `equivalence_keeps_absolute_and_relative_maxima_independently`、`equivalence_comparator_rejects_excess_errors_and_nonfinite_values` |
| B18 | 負の参照値で最大の誤差を更新しない | `equivalence_keeps_absolute_and_relative_maxima_independently` |
| B18 | 非有限の値を合格にする | `equivalence_comparator_rejects_excess_errors_and_nonfinite_values` |
| B19 | 逆伝播と最適化の区間の欄を入れ替える | `cpu_bench_reports_backward_and_optimizer_intervals` |
| B19 | 最適化の区間を測らずに0とする | `cpu_bench_reports_backward_and_optimizer_intervals`、`layerstack_cpu_update_reports_loss_and_intervals_and_updates_weights`、`simple_cpu_update_returns_both_measured_intervals` |
| B19 | 更新の時間を供給の時間に含める | `bench_supply_counts_batch_construction_but_not_updates`、`bench_supply_time_excludes_measured_updates` |
| B20 | LayerStackのカーネルのソースに構文の誤りを入れる | `nnue::layerstack::gpu::tests::cuda_sources_compile_with_nvrtc` |
| B20 | Simpleのカーネルのソースに構文の誤りを入れる | `nnue::simple::gpu::tests::cuda_sources_compile_with_nvrtc` |
| B21 | 検証していない進行を成果物として保存する | `time_limit_before_initial_validation_exits_incomplete_without_network` |
| B22 | 最初の期限の判定を除く | `epoch_deadline_is_checked_at_zero_and_every_65536_records`、`epoch_checks_deadline_before_consuming_first_or_periodic_record_error`ほか1件 |
| B22 | 65,536件ごとの期限の判定を除く | `epoch_deadline_is_checked_at_zero_and_every_65536_records`、`epoch_checks_deadline_before_consuming_first_or_periodic_record_error` |
| B22 | 書き出した後の期限の判定を除く | `epoch_checks_deadline_after_all_records_are_written` |
| B23 | 必須の欄の欠落を、種別の不一致として返す | `configuration_reports_which_required_field_is_missing` |
| B24 | 終局の後の局面でも評価器を呼ぶ | `move_rows_never_evaluates_terminal_positions`ほか2件 |

設計書が挙げる変異のほかに、実装役が次の変異を入れ、すべて検出を報告した。

| 項目 | 入れた変異 | 失敗したテスト |
|---|---|---|
| B18 | 0の参照値を相対の誤差の最大に含める | `equivalence_keeps_absolute_and_relative_maxima_independently` |
| B18 | 2つの構造のコマンドが、更新のときの損失の比較を省く（それぞれ） | GPUを使う`gpu_check_equivalence_reports_compared_forward_validation_and_updates`（比較の件数の不一致） |
| B19 | Simpleの計測の結果を捨てる | `cpu_bench_first_update_uses_restored_moments` |
| B22 | 期限を確かめる間隔を65,535件にする | `epoch_deadline_is_checked_at_zero_and_every_65536_records` |
| B23 | 配列の形、メタデータの形、モデルの種別、および対応していない形式の原因を、それぞれ取り違える | `array_schema_rejects_missing_extra_type_and_shape`ほか、`checkpoint_rejects_metadata_with_wrong_shape`、`checkpoint_rejects_mismatched_model_kind`、`direct_supports_integer_evaluation_but_has_no_float_checkpoint` |

### 差分のレビューを受けた追加の修正

差分のレビューは、GPT系とGemini系の2つの分析役に同じ差分を渡して行った。
2つの分析役は、本番コードに挙動を変える差分はないと判定し、テストの検出力について次の4点を指摘した。
4点とも採り、コミット`5579b846`でテストを強めた。

- B18：負の参照値の2つの事例の相対の誤差が同じ値だったので、絶対の誤差の最大を更新したときだけ相対の誤差の最大も更新する誤りを見つけられなかった。2つの最大が別々の組から決まる値に替えた。
- B19：2つの構造の計測のテストを共有のメソッドのテストへ統合したので、片方の構造だけが計測の欄を0で返す誤りと、LayerStackのCPUの更新が重みを更新しない誤りを見つけるテストがなくなっていた。構造ごとに、渡した時計が計測に使われて2つの欄が正になることを確かめる代表例を置いた。LayerStackの代表例は、1局面の更新で、損失の値と、バイアスが更新されることも確かめる。時計は単調に進む手動の時計であり、読んだ回数や順序は固定していない。
- B19：共有のメソッドだけを検査するテストがLayerStackのテストのファイルにあったので、共有の計測のテストのファイルへ移した。
- B23：メタデータの配列の検査のテストが、形の不一致だけを与えていた。型だけが違う事例を足した。

追加の後に、実装役が次の変異を入れ、すべて検出を報告した。

| 入れた変異 | 失敗したテスト |
|---|---|
| 絶対の誤差の最大を更新したときだけ、相対の誤差の最大を更新する | `equivalence_keeps_absolute_and_relative_maxima_independently` |
| LayerStackの計測が、最適化の欄または逆伝播の欄を0で返す | `layerstack_cpu_update_reports_loss_and_intervals_and_updates_weights` |
| Simpleの計測が、最適化の欄または逆伝播の欄を0で返す | `simple_cpu_update_returns_both_measured_intervals` |
| LayerStackのCPUの更新が、最適化を呼ばない | `layerstack_cpu_update_reports_loss_and_intervals_and_updates_weights`（バイアスの検証） |
| LayerStackのCPUの更新が、逆伝播を呼ばない、または計測の既定値を返す | `layerstack_cpu_update_reports_loss_and_intervals_and_updates_weights`（損失の検証） |
| Simpleの計測が、渡した時計を使わない | `simple_cpu_update_returns_both_measured_intervals` |
| メタデータの配列の型の条件を除く | `checkpoint_rejects_metadata_with_wrong_shape` |

### CUDAのライブラリがない環境の検査

設計書は、項目B20の検査が作業機とCIで動くと述べている。
実際には、`scripts/ci/run_cuda_environment_tests.sh`の全体は、CUDAのライブラリがないことを確かめる既存の3件を含むので、CUDAのドライバとNVRTCのある作業機では、その3件が失敗する。
この3件の失敗は本フェーズの変更の前からの動作であり、[NNUE学習の応用運用とリファレンス](../../guides/nnue-training-operations.md)も、作業機ではスクリプトを実行しないと定めていた。

実装役が、作業機のCUDAのライブラリを見えなくした隔離の環境でスクリプトの全体を実行したところ、ライブラリがない状態の2件と、NVRTCだけを足した状態の3件がすべて通った。
項目B20の2つの変異も、この隔離の環境でスクリプトを実行して検出された。
カーネルのコンパイルの2件だけは、NVRTCがあればどの環境でも動くので、作業機では名前を指定して実行でき、主エージェントが2件とも通ることを確かめた。
この手順は、同じ手引きに書いた。

### テストを削った項目の検出力

項目B19では、2つの構造の計測のテストから、処理が時計を読む順に合わせた時刻の列を除いた。
除く前のテストが見つけられた、区間の欄の入れ替え、片方の区間の欠落、および構造ごとの計測の欄の欠落は、上の表のとおり、除いた後も検出される。
項目B21では、本番コードを変えずに、テストが使う計算を、重みを確保する実際の計算からテスト用の軽い計算に替えた。
替えた後のテストは、学習と検証が呼ばれたら失敗し、保存と書き出しは実際のファイルを作るので、検証を済ませていない途中の状態を保存する誤りを検出する。

### 挙動を変えていないことの確認と、テスト

`cargo fmt --all --check`は成功し、`cargo nextest run -p minase-trainer`は371件を実行してすべて通った（30件は`#[ignore]`による除外）。
固定の乱数の種で学習を行う`crates/minase-trainer/tests/`の統合テストは、期待値を変えずに通った。
このディレクトリで変更したのは`fm_train.rs`だけであり、変更は、モデルの種別の不一致の検査を文字列から列挙子へ移したものである。
`crates/minase-trainer/src/nnue/simple/bench/tests.rs`と`crates/minase-trainer/src/nnue/layerstack/bench/tests.rs`に、処理が時計を読む順に合わせた時刻の列は残っていない。

## 結論

フェーズ4は、項目B18からB24のそれぞれの変異の検出、時刻の列がテストに残っていないこと、および固定の乱数の種の統合テストが期待値を変えずに通ったことによって、設計書のフェーズの完了の条件を満たした。
