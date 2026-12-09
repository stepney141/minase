# CIの各ジョブの所要時間と、cargo-nextestとの比較（フェーズ0）

## 目的

[テストの方針を既定値と機械的な検査で強制する設計書](../../plans/archived/test-policy-enforcement.md)のフェーズ0の項目1として、継続的インテグレーション（CI）の各ジョブの所要時間を、依存のビルドのキャッシュが効く実行と効かない実行で3回ずつ測り、ジョブの時間の上限`timeout-minutes`を設計書の決め方（正常な実行の最大の所要時間の2倍を5分単位に切り上げる）で決める。
あわせて、同じテストの集合を標準の`cargo test`とテストランナーcargo-nextestで実行した所要時間と、遅いテストの上位を測り、利用者がcargo-nextestの導入を判断する材料にする。
[lintの抑制の理由、最小対応版、および学習器のunsafeの範囲を検査で強制する設計書](../../plans/archived/lint-reasons-msrv-and-trainer-unsafe.md)のフェーズ0の(4)（変更の前の`rust`ジョブの所要時間）も、この測定で兼ねる。

## コマンドライン

測定は2026年12月9日に行った。
キャッシュが効く実行は、CIの設定を変えていない作業ブランチ`test-policy-enforcement`で、次のコマンドを3回実行した。
ワークフローは同じブランチの待機中の実行を新しい起動で取り消すので、前の実行の完了を待ってから次を起動した。

```console
gh workflow run ci.yml --ref test-policy-enforcement
```

キャッシュが効かない実行は、使い捨てのブランチ`test-policy-enforcement-phase0-cold`で同じコマンドを3回実行した。
このブランチは、作業ブランチの`.github/workflows/ci.yml`の3つの`Swatinem/rust-cache@v2`に`prefix-key: cold-${{ github.run_id }}-${{ github.run_attempt }}`と`save-if: "false"`を、`astral-sh/setup-uv@v5`に`enable-cache: false`を足したものであり、ほかは変えていない。
キャッシュの有無は、ログの`Cache restored successfully`と`No cache found.`で確かめた。

cargo-nextestとの比較は、同じ使い捨てのブランチに足した一時的なジョブで3回測った。
ジョブは、`taiki-e/install-action@nextest`でcargo-nextestを導入し、キャッシュを使わずに次の順で実行する。

```console
cargo test --workspace --lib --bins --tests --no-run
cargo test --workspace --lib --bins --tests
cargo nextest run --workspace --lib --bins --tests --status-level pass --final-status-level slow --no-fail-fast
```

doctest（文書のコード例のテスト）はcargo-nextestが実行しないので、両方から除いた。
所要時間は、GitHubが記録したジョブとステップの開始と終了の時刻の差、および2つの実行コマンドの前後の`date +%s.%N`の差である。

## エンジン

測定の対象は、ブランチ`test-policy-enforcement`のコミット`9980d295`であり、この時点のmasterと同じである。
対局はしていないので、対局に使う規則の組（規則セット）は関係しない。

## 環境

GitHubが提供する`ubuntu-latest`のランナー（ジョブを実行する計算機）であり、イメージは`ubuntu-26.04`、論理CPUは4個である。
cargo-nextestとの比較の3回のCPUは、AMD EPYC 9V74、AMD EPYC 7763、AMD EPYC 9V74だった。実行ごとに割り当てられる計算機が違う。
ツールチェーンは安定版のRust 1.100.0、cargo-nextestは0.9.152である。

## 結果

### ジョブの所要時間

単位は秒である。実行の番号は、GitHub Actionsの実行の番号である。

| キャッシュ | 実行の番号 | `rust` | `rust-features` | `rust-wasm` | `python` |
|---|---|---:|---:|---:|---:|
| 効く | 48273225372 | 313 | 220 | 22 | 37 |
| 効く | 48273246118 | 357 | 209 | 18 | 24 |
| 効く | 48275238029 | 358 | 220 | 17 | 33 |
| 効かない | 48273220016 | 374 | 300 | 22 | 35 |
| 効かない | 48273241161 | 320 | 229 | 40 | 30 |
| 効かない | 48275411648 | 411 | 281 | 30 | 31 |
| 最大 | | 411 | 300 | 40 | 37 |

`Swatinem/rust-cache`が保存するのは依存のcrateのビルドの成果物だけで、大きさは`rust`ジョブで約109 MiBである。ワークスペースのcrateは毎回ビルドするので、キャッシュの有無による差は、実行ごとの計算機の違いによる差と同じ程度だった。

`rust`ジョブのステップごとの時間は次のとおりである。チェックアウトは3〜4秒だった。

| キャッシュ | 実行の番号 | clippy | `cargo test --workspace` | rustdoc | doctest |
|---|---|---:|---:|---:|---:|
| 効く | 48273225372 | 27 | 238 | 6 | 26 |
| 効く | 48273246118 | 26 | 277 | 5 | 34 |
| 効く | 48275238029 | 25 | 276 | 6 | 33 |
| 効かない | 48273220016 | 31 | 293 | 5 | 33 |
| 効かない | 48273241161 | 32 | 245 | 4 | 27 |
| 効かない | 48275411648 | 26 | 339 | 5 | 28 |

`cargo test --workspace`のステップは、テストのバイナリのビルドとテストの実行を含む。
下の比較のジョブでは、キャッシュのない状態からのテストのバイナリのビルドが169〜232秒、テストの実行が80〜85秒だったので、このステップの時間の約7割はビルドである。
`rust-features`ジョブは、フィーチャ限定のテストのステップが123〜191秒、駒と升の組ごとの点数の表（PST）をエンジンに埋め込むフィーチャ`embedded-pst-search`のテストのステップが68〜94秒だった。

### 標準の実行とcargo-nextestの比較

| 実行の番号 | CPU | テストのバイナリのビルド | `cargo test` | `cargo nextest run` | cargo-nextestが実行した件数 |
|---|---|---:|---:|---:|---:|
| 48276842171 | AMD EPYC 9V74 | 178秒 | 79.7秒 | 72.6秒 | 2,140件（除外35件） |
| 48277931293 | AMD EPYC 7763 | 232秒 | 84.5秒 | 77.1秒 | 2,140件（除外35件） |
| 48279169618 | AMD EPYC 9V74 | 169秒 | 84.7秒 | 71.8秒 | 2,140件（除外35件） |

除外の35件は`#[ignore]`のテストである。
cargo-nextestはテスト1件を1プロセスで実行するが、3回とも標準の実行より7〜13秒短かった。
1回目の実行でcargo-nextestが報告した、時間のかかったテストの上位10件は次のとおりである。

| 秒 | テスト |
|---:|---|
| 17.9 | `minase-trainer::train_cli cpu_resume_around_and_inside_epoch_is_bit_identical_with_changed_budgets` |
| 9.1 | `minase-trainer nnue::simple::gpu::training_tests::cpu_marked_and_legacy_resume_match_uninterrupted_training` |
| 7.6 | `minase-trainer::train_cli cli_time_limit_preserves_checkpoint_and_resume_matches_continuous_training` |
| 6.1 | `minase::lishogi_import games_filter_in_specified_order_and_preserve_details_and_records` |
| 6.1 | `minase-core game::adjudication::tests::reference::articles_21_23_31_32_random_games_match_full_generation` |
| 5.5 | `minase-trainer::train_cli subsampling_changes_only_training_and_spill_resume_repeats_it` |
| 5.3 | `minase-trainer::train_cli cpu_validation_interval_does_not_change_training` |
| 5.2 | `minase-trainer::spill cpu_spill_training_resumed_mid_epoch_matches_the_uninterrupted_run` |
| 4.5 | `minase-trainer::train_cli training_report_matches_selected_network_and_samples` |
| 4.1 | `minase search::alphabeta::tests::network::both_structures_search_all_bench_positions_to_depth_three` |

2,140件のうち、2秒以上かかったテストは21件だった。

## 結論

設計書の決め方を当てはめると、ジョブの時間の上限は、`rust`が15分（最大411秒の2倍の822秒を切り上げ）、`rust-features`が10分（最大300秒の2倍の600秒）、`rust-wasm`が5分、`python`が5分になる。
ジョブにステップを足した後は、設計書の「依存関係」節の規則に従って測り直す。
cargo-nextestは、4個の論理CPUのランナーで標準の実行より遅くならなかった。テスト1件を1プロセスで実行することによる所要時間の増加は、この測定では現れていない。
cargo-nextestを導入してテスト1件ごとの時間の上限を課すかどうかは、設計書の定めのとおり利用者が決める。最も遅いテストは約18秒であり、上限を課す場合の余裕の目安になる。
