# CUDAのライブラリがない環境の学習器のエラーをCIで確かめた結果(フェーズ3)

## 目的

[テストの道具と実行環境の設計書](../../plans/archived/test-tooling-and-environments.md)のフェーズ3の完了の条件を判定する。
評価関数の学習器は、CUDAの実行時コンパイラNVRTCがなければ`CompilerUnavailable`を、NVIDIAのドライバがなければ`DriverUnavailable`を返す。
この2つのエラーは、ライブラリのない環境でしか確かめられないので、GitHub ActionsのCI(自動テスト)のランナーで実行する3件のテストを足した。
本記録は、その3件がCIで成功することと、設計書が挙げる3つの誤り(変異)を入れるとCIが失敗することを確かめる。

## 手順とコマンドライン

確認は2026年12月3日(日本時間)に行った。
3件のテストは`crates/minase-trainer/src/nnue/gpu/tests.rs`にあり、`#[ignore]`で通常の実行から外してある。
CIのジョブ「Rust fmt, clippy, and tests」のステップが、次のスクリプトで名前を指定して実行する。

```console
scripts/ci/run_cuda_environment_tests.sh
```

スクリプトは、NVRTCもドライバもないランナーの環境のまま2件を実行する。
続いて、`tools/train/zero/uv.lock`が固定する`nvidia-cuda-nvrtc`のwheel(Pythonのパッケージのファイル)を取得してSHA-256を照合し、展開したNVRTCだけを`LD_LIBRARY_PATH`に足して、残りの1件を実行する。

変異は、変異ごとに使い捨てのブランチを作って1つずつ入れ、3件のテストだけを実行するジョブをCIで起動した。
確認の後、使い捨てのブランチは手元とGitHubの両方から消した。

テストの名前を変えるとスクリプトが失敗することは、名前を1つ書き換えたスクリプトの写しを作業機で実行して確かめた。

## 対象

変異のない実行の対象は、ブランチ`test-tooling-and-environments`のコミット`d96c5aee`である。
変異は、同じコミットの`crates/minase-trainer/src/nnue/gpu/device.rs`へ入れた。
ランナーは`ubuntu-latest`(Ubuntu 26.04、イメージの版20261111.635)である。

## 結果

変異のない実行(実行の番号46928730533)では、ジョブが成功し、3件とも成功と表示された。
ランナーの共有ライブラリの一覧に、NVRTCとCUDAのドライバはなかった。

| 状態 | テスト | 結果 |
|---|---|---|
| NVRTCもドライバもない | `nnue::gpu::tests::without_cuda_libraries_compilation_reports_compiler_unavailable` | 成功 |
| NVRTCもドライバもない | `nnue::gpu::tests::without_cuda_libraries_device_reports_driver_unavailable` | 成功 |
| NVRTCだけがある | `nnue::gpu::tests::with_only_nvrtc_compilation_succeeds_and_device_reports_driver_unavailable` | 成功 |

変異を入れた実行は、3つともジョブが失敗した。

| 変異 | 実行の番号 | 失敗したテスト |
|---|---|---|
| `compile_sources`のNVRTCの有無の判定を消す | 46930763916 | `without_cuda_libraries_compilation_reports_compiler_unavailable`(NVRTCを読み込む処理がpanicした) |
| `compile_sources`がNVRTCではなくドライバの有無を調べる | 46930782583 | `with_only_nvrtc_compilation_succeeds_and_device_reports_driver_unavailable`。何もない状態の2件は成功した |
| 2つのエラーを入れ替えて返す | 46930801829 | `without_cuda_libraries_compilation_reports_compiler_unavailable`と`without_cuda_libraries_device_reports_driver_unavailable` |

名前を書き換えたスクリプトの写しは、テストを実行する前に、その名前のテストが一覧にないというエラーを出して終了コード1で終わった。

## 結論

設計書のフェーズ3の完了の条件のうち、CIでの3件の成功、テストの名前を変えたときのスクリプトの失敗、および3つの変異でのテストの失敗を満たした。
2つ目の変異は、NVRTCだけがある状態のテストだけが検出した。何もない状態の2件だけでは、NVRTCの有無を調べるべき箇所でドライバの有無を調べる誤りを検出できない。
