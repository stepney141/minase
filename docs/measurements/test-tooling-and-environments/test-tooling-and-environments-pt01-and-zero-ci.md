# ONNX Runtimeの推論の検査とzeroのCIの確認（フェーズ4と5）

## 目的

[テストの道具と実行環境の設計書](../../plans/archived/test-tooling-and-environments.md)のフェーズ4とフェーズ5の完了の条件を確かめる。
フェーズ4では、AlphaZero型の学習の道具（`tools/train/zero`、以下zero）のテストが、PythonのONNX Runtimeがないとネット（学習するニューラルネットワーク）の推論の検査を黙って飛ばす問題を直した。この問題を、設計書は[2026年12月2日のテスト監査](../../audits/test-audit-2026-12-02.md)の候補番号でPT01と呼ぶ。ONNX Runtimeは、学習したネットを推論するライブラリである。
フェーズ5では、zeroのうちCPUで実行できるテストを、継続的インテグレーション（CI）の独立したジョブ`zero`で実行するようにし、飛ばしたテストが1件でもあれば失敗するテストの実行のコマンド`tests.strict_run`を足した。
確かめるのは、学習と推論の実行に使う依存のパッケージが変わっていないこと、検査が飛ばされずに実行されて誤りを検出すること、`zero`ジョブの所要時間が基準の10分に収まること、および`zero`ジョブが通常の契機（プルリクエスト）で起動して成功することと、手動の起動で10回連続して成功することである。
フェーズ0の測定は[別の記録](test-tooling-and-environments-zero-ci-phase0.md)にあり、そのときは`zero`ジョブが10分を超えた。

## コマンドライン

確認は2026年12月9日に行った。

フェーズ4の確認は、作り直したイメージの[開発用のコンテナ](../../guides/dev-container.md)の中で行った。
依存が変わっていないことは、フェーズ4の変更の前後で、Pythonのパッケージを管理する道具uvの次の出力（`tools/train/zero`で実行する）を比べて確かめた。

```console
uv export --frozen --no-dev
```

フェーズ4は、GPUがないと黙って飛ばされていた、GPUで入力面の符号化を照合するテストも、名指しで実行して飛ばされないテストへ移した。推論の検査とこのテストは、`tools/train/zero`で次のように名指しして実行した。

```console
uv run --frozen python -m unittest -v tests.test_net.NetTests.test_onnx_policy_matches_rounded_forward_logits
uv run --frozen python -m unittest -v tests.cuda_encoding
CUDA_VISIBLE_DEVICES= uv run --frozen python -m unittest -v tests.cuda_encoding
```

zeroの標準のコマンドは、フェーズ5で足した次の入口である。

```console
uv run --frozen python -m tests.strict_run
```

変異（検査の検出力を確かめるために一時的に入れる誤り）は、作業ブランチの変更を写した一時的な複製に入れ、確認の後に取り除いた。

CIの`zero`ジョブは、作業ブランチに対して次のコマンドで手動で起動した。前の実行の完了を待ってから次を起動し、10回続けた。

```console
gh workflow run ci.yml --ref test-tooling-and-environments
```

`zero`ジョブは、依存とビルドの成果物をキャッシュとして保存せず、道具の導入、wheel（Pythonのパッケージのファイル）の取得、教師データを読む拡張モジュール`mnsd_reader`のビルド、および`tests.strict_run`を順に実行する。
ステップごとの時刻は`gh run view <実行の番号> --json jobs`で、ログは`gh run view <実行の番号> --log`で取得した。

## 対象

フェーズ4の確認の対象は、ブランチ`test-tooling-and-environments`のコミット`6d2493ed`（フェーズ4の実装）である。
CIの確認の対象は、同じブランチのコミット`81ec372c`（フェーズ5の実装）である。10回の手動の起動と、プルリクエストでの起動は、すべてこのコミットで行った。
uvは0.13.4、Rustは1.98.0である（`tools/train/zero/env.sh`）。対局はしていないので、対局に使う規則の組（規則セット）は関係しない。

## 環境

フェーズ4の確認には、作業用の計算機（Intel Core Ultra 7 265KF、20コア20スレッド、GeForce RTX 3060 Ti）の上の開発用のコンテナを使った。
CIの確認は、GitHubが提供する`ubuntu-latest`のランナー（ジョブを実行する計算機、イメージは`ubuntu-26.04`、GPUはない）で行った。

## 結果

### フェーズ4（推論の検査）

`uv export --frozen --no-dev`の出力は、変更の前後で一致した。`tools/train/zero/env.sh`に差分はない。
ONNX Runtimeは、開発用の依存グループにだけ`onnxruntime==1.31.1`として加わった。

| 確認 | 結果 |
|---|---|
| 作り直したイメージで推論の検査を名指しして実行する | 飛ばされずに成功した |
| `onnxruntime`を環境から外して同じ検査を実行する | `ModuleNotFoundError: No module named 'onnxruntime'`のエラーで失敗した（終了コード1）。確認の後に環境を戻した |
| ネットの書き出しの方策の列を入れ替える変異 | 推論の検査が、バッチの大きさ1と3の両方で、出力の差が許容差を超えたとして失敗した |
| GPUの入力面の符号化のテストを、実際のGPUで実行する | 成功した |
| 同じテストを`CUDA_VISIBLE_DEVICES=`（GPUを見せない設定）で実行する | 飛ばされずにエラーで失敗した |
| 作り直したイメージのコンテナで`tests.strict_run`を実行する | 359件がすべて成功し、飛ばしたテストは0件だった（2回実行して2回とも同じ） |

### フェーズ5（飛ばしたテストで失敗する入口）

`tests.strict_run`のテスト7件は、すべて成功した。次の変異は、どれも名指しのテストを失敗させた。

| 変異 | 失敗したテスト |
|---|---|
| 飛ばしたテストの判定を外す | `tests.test_strict_run.StrictRunTests.test_skipped_test_is_reported_and_rejected` |
| 失敗を成功として返す | `tests.test_strict_run.StrictRunTests.test_assertion_failure_returns_nonzero` |
| 子プロセスとして起動されるワーカー`tests/fabric_cleanup_worker.py`のテストに、飛ばすテストを1件足す | そのワーカーを起動する親のテスト`tests.test_fabric.FabricTests.test_process_group_cleanup_on_success_and_exception_in_torchrun`と`tests.test_fabric.FabricSettingsTests.test_ddp_keeps_bucket_order_and_broadcasts_rank_zero_buffers` |

設計書はワーカーの例として`tests/lr_worker.py`を挙げていたが、6つのワーカーのうち`unittest`でテストを実行するのは`tests/fabric_cleanup_worker.py`だけだったので、このワーカーも、飛ばしたテストを失敗として扱う`tests.strict_run`の実行の関数を呼ぶ形に改め、変異もこのワーカーで確かめた。

### `zero`ジョブの所要時間と安定性

10回の手動の起動は、すべて成功した。10回とも359件を実行し、飛ばしたテストは0件だった。
ジョブの出力には、10回とも、推論の検査`tests.test_net.NetTests.test_onnx_policy_matches_rounded_forward_logits`が成功として現れた。
所要時間の単位は秒である。「テストの本体」はステップの時間であり、括弧の中は`unittest`が表示した実行の時間である。右端の列は、比べるために、同じ実行の`ci.yml`のほかのジョブのうち最も時間がかかったものの所要時間を示す。

| 回 | 実行の番号 | 道具の導入 | wheelの取得 | `mnsd_reader`のビルド | テストの本体 | ジョブの合計 | 同じ実行のほかのジョブの最大 |
|---|---|---:|---:|---:|---:|---:|---:|
| 1 | 48281501557 | 8 | 65 | 53 | 260（244.8） | 397 | 312 |
| 2 | 48282697470 | 9 | 72 | 56 | 268（253.4） | 411 | 327 |
| 3 | 48283910815 | 10 | 111 | 51 | 316（301.2） | 495 | 256 |
| 4 | 48285392456 | 10 | 44 | 55 | 260（244.8） | 377 | 395 |
| 5 | 48286584194 | 8 | 108 | 39 | 368（357.4） | 534 | 343 |
| 6 | 48288200469 | 8 | 76 | 41 | 300（288.7） | 432 | 381 |
| 7 | 48289520689 | 8 | 53 | 44 | 339（325.8） | 452 | 309 |
| 8 | 48293504287 | 8 | 110 | 38 | 307（295.9） | 471 | 352 |
| 9 | 48294886511 | 8 | 117 | 44 | 319（307.4） | 496 | 423 |
| 10 | 48296357727 | 7 | 51 | 38 | 280（269.6） | 382 | 364 |

ジョブの合計は377〜534秒であり、10回とも基準の10分（600秒）に収まった。フェーズ0の測定（10分23秒〜13分48秒、テスト1件の失敗）と比べて短くなり、失敗もなくなった。
wheelの取得の後、uvのキャッシュは8.5 GBであり、空きディスクの最小値は10回とも77 GB以上だった。

通常の契機である`pull_request`では、作業ブランチからmasterへのプルリクエスト18番で`zero`ジョブが起動し、成功した（実行の番号48280379937、同じコミット`81ec372c`）。

### 並行する処理がある計算機での失敗の観測

フェーズ5の実装の確認の途中で、開発用のコンテナの中で`tests.strict_run`を1回実行したとき、359件のうち2件が失敗した。
このとき同じ計算機では、ほかの設計書の測定とビルドが並行して走っていた。この実行の時点の負荷平均は記録していないが、同じ日の別の時点では、論理CPUの数（20）を超える約35を観測した。出力は[container-full-run-under-load.log](test-tooling-and-environments-pt01-and-zero-ci/container-full-run-under-load.log)に保存した。

- `tests.test_batch_assignment.TrainingAssignmentTests.test_updates_and_resume_feed_the_assigned_data_rows`は、2つのプロセスで学習を回す子プロセスが、テストの定める180秒の期限までに終わらずに失敗した。
- `tests.test_runner.CycleTests.test_complete_cycle_records_spans_and_one_clock_per_monitored_job`は、待機の関数`sleep`が呼ばれないことの確認で失敗した。このテストを単独で実行すると成功した。

その後の開発用のコンテナでの2回の実行と、CIの11回の実行では、どちらのテストも成功した。
1つ目の失敗は、負荷で子プロセスが遅くなり、期限を超えたためと考えられる。2つ目の失敗の原因は特定していない。1つ目のテストの期限切れの後に同じプロセスで実行されたことが関係した可能性があるが、確かめていない。
どちらも1回だけの観測であり、再実行で通ったことを理由に問題なしとはしない。同じテストがふたたび失敗したら、[テストの手引き](../../guides/testing-minase-rules.md)の「不安定なテスト」の規則に従って原因を調べる。

## 結論

フェーズ4とフェーズ5の完了の条件は、すべて満たした。
学習と推論の実行に使う依存は変わっておらず、推論の検査は飛ばされずに実行され、ONNX Runtimeがない環境と、書き出しの誤りの両方で失敗する。
`zero`ジョブは、通常の契機で起動し、手動の起動で10回連続して成功し、実行した件数は毎回359件で同じだった。所要時間の最大は534秒であり、基準の10分に収まる。
`zero`ジョブに付ける時間の上限（`timeout-minutes`）は、[テストの方針を既定値と機械的な検査で強制する設計書](../../plans/archived/test-policy-enforcement.md)の決め方（正常な実行の最大の所要時間の2倍を5分単位に切り上げる）を当てはめて、20分にした。
並行する処理がある計算機で1回だけ観測した2件の失敗は、記録にとどめ、本マイルストーンでは直していない。
