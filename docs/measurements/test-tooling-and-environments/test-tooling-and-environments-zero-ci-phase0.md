# zeroのCPUのテストをGitHub Actionsで走らせたときの所要時間（フェーズ0）

## 目的

AlphaZero型の学習の道具（`tools/train/zero`、以下zero）のCPUで実行できるテストを、GitHub ActionsのCI（自動テスト）の独立したジョブで走らせたときの所要時間と資源を測り、[テストの道具と実行環境の設計書](../../plans/archived/test-tooling-and-environments.md)のフェーズ0の基準（3回のジョブの時間の最大が10分以内）を満たすかを判定する。

## コマンドライン

測定は2026年12月3日（日本時間）に行った。
作業用のブランチ`test-tooling-and-environments`の`.github/workflows/ci.yml`に足した`zero`ジョブを、次のコマンドで3回、手動で起動した。

```console
gh workflow run ci.yml --ref test-tooling-and-environments
```

ジョブは、依存とビルドの成果物をキャッシュとして保存せず、次の順に実行する。

```console
# tools/train/zeroで実行する。uvとRustの版はenv.shから読む
source ./env.sh
curl -LsSf "https://astral.sh/uv/$UV_VERSION/install.sh" | env UV_UNMANAGED_INSTALL="$ZERO_DIR/.runtime/bin" sh
curl -LsSf https://sh.rustup.rs | sh -s -- --default-toolchain none --profile minimal --no-modify-path -y
rustup toolchain install "$RUST_TOOLCHAIN" --profile minimal
uv sync --frozen --no-install-local    # wheelの取得
uv sync --frozen                       # mnsd_readerのビルド
uv run --frozen python -m unittest discover -s tests -t . -v
```

`setup.sh`が行うONNX Runtimeのネイティブ版の書庫の取得は、CPUのテストに要らないので行わない。
この時点のテストは、CUDAを要する1件とPythonのONNX Runtimeを要する1件を自分で飛ばす作りであり、飛ばしたテストでジョブを失敗させる判定はまだ入れていない。
ステップごとの時刻は`gh run view <実行の番号> --json jobs`で、ログは`gh run view <実行の番号> --job <ジョブの番号> --log`で取得した。

## 対象

ブランチ`test-tooling-and-environments`のコミット`f3674ef4`である。
このコミットは、masterのコミット`e473d335`に`zero`ジョブだけを足したもので、zeroのテスト、`pyproject.toml`、および`uv.lock`はmasterと同じである。
uvは0.13.4、Rustは1.98.0である（`tools/train/zero/env.sh`）。

## 環境

GitHubが提供する`ubuntu-latest`のランナーで、イメージは`ubuntu-26.04`（Ubuntu 26.04.1）、ランナーの版は2.338.2である。
GPUはない。
ランナーのCPUの型とコア数は、ジョブが出力していないので記録なしとする。
ジョブの開始時の空きディスクは87 GBだった。

## 結果

3回とも、zeroのジョブは10分を超え、テスト1件の失敗で終わった。

| 回 | 実行の番号 | 道具の導入 | wheelの取得 | `mnsd_reader`のビルド | テストの本体 | ジョブの合計 | CI全体の経過時間 |
|---|---|---:|---:|---:|---:|---:|---:|
| 1 | 46921915566 | 9秒 | 161秒 | 43秒 | 608秒 | 13分48秒 | 13分52秒 |
| 2 | 46924284891 | 9秒 | 61秒 | 52秒 | 493秒 | 10分23秒 | 10分28秒 |
| 3 | 46924788514 | 7秒 | 208秒 | 35秒 | 499秒 | 12分37秒 | 12分37秒 |

ステップの時間は、GitHubが記録したステップの開始と終了の時刻の差である。
ジョブの合計は、ジョブの開始から終了までである。
CI全体の経過時間は、実行の作成から最後のジョブの終了までである。3回目は、同じブランチの2回目の実行が終わるまで7分22秒待たされたので、最初のジョブの開始から数えた。
3回とも、zeroのジョブがCIの中で最も遅く、既存のジョブは最長でも6分36秒（`rust`ジョブ、1回目）で終わった。

`unittest`が表示したテストの本体の時間は、1回目から順に596.350秒、479.431秒、489.002秒であり、3回とも330件を実行した。
1回目のログの時刻から求めた、時間のかかったモジュールは、`test_train`が約230秒、`test_replay_buffer`が約140秒、`test_fabric`が約61秒、`test_compile`が約36秒、`test_cli`が約33秒、`test_lr_schedule`が約18秒である。

取得量と空きディスクは、3回とも同じだった。
wheelの取得の後、uvのキャッシュと`.venv`はどちらも8.5 GB（ハードリンクを別々に数えた値）であり、空きディスクの最小値は77 GBだった。

飛ばされたテストは、3回とも次の2件である。

- `tests.test_encoding.EncodingTests.test_all_fixture_input_planes_on_cuda`（CUDAがない）
- `tests.test_net.NetTests.test_onnx_policy_matches_rounded_forward_logits`（PythonのONNX Runtimeがない）

失敗したテストは、3回とも`tests.test_train.TrainTests.test_one_and_two_ranks_have_the_same_updates`である。
`torch.testing.assert_close`が、1つのランク（分散学習の各プロセス）で学習した結果と2つのランクで学習した結果の差を、許容差を超えるとして報告した。

| 回 | 一致しなかった要素 | 絶対値の差の最大（許容は1e-05） |
|---|---|---|
| 1 | 22,896個のうち209個 | 3.154575824737549e-05 |
| 2 | 22,896個のうち211個 | 3.1560659408569336e-05 |
| 3 | 22,896個のうち209個 | 3.154575824737549e-05 |

差が最大の要素の添字は、3回とも`(10, 104, 2, 0)`だった。
作業機（Intel Core Ultra 7 265KF、GPUあり）では、同じテストが2026年12月2日に通っている（[テスト監査の適用の記録](../../audits/test-audit-2026-12-02/cleanup.md)の「検証」節）。

基準の3回とは別に、同じ日にフェーズ3の変更を足したコミット`d96c5aee`でCIを1回起動した（実行の番号46928730533）。この変更はzeroのテストと依存を変えない。
このときは同じテストが通り、zeroのジョブは`OK (skipped=2)`で成功した。ジョブの合計は11分50秒で、wheelの取得が28秒、`mnsd_reader`のビルドが51秒、テストの本体が614秒（`unittest`の表示は600.174秒）だった。
同じ内容のテストが、実行によって失敗することも通ることもある。実行ごとに割り当てられるランナーの計算機の違いが原因かどうかは、確かめていない。

ONNX Runtimeのネイティブ版の書庫の配布元（`https://github.com/microsoft/onnxruntime/releases/download/v1.31.1/onnxruntime-linux-x64-gpu_cuda13-1.31.1.tgz`）は、同じ日の作業機からの確認で、HTTPの404を返した。

## 結論

zeroのジョブの時間の最大は13分48秒で、フェーズ0の基準の10分を超えた。時間の大半はテストの本体（約8〜10分）であり、wheelの取得（1〜3分半）を除いても10分に近い。
あわせて、ランナーでは`test_one_and_two_ranks_have_the_same_updates`が基準の3回とも同じ形で失敗し、別の1回では通った。このテストは、[テストの手引き](../../guides/testing-minase-rules.md)の「不安定なテスト」の規則に従って原因を調べる対象である。
設計書のフェーズ0の定めに従い、ジョブの構成とこのテストの扱いを利用者と決めて、設計書を改訂する。
