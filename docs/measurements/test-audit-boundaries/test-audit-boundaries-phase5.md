# AlphaZero型の学習の道具の2項目の境界の整理の検証（フェーズ5）

## 目的

[テストが判断のある段を直接検査できるように本番コードの境界を整える設計書](../../plans/archived/test-audit-boundaries.md)のフェーズ5（項目B25とB26）として、AlphaZero型の学習の道具`minase_zero`（`tools/train/zero/`）の変更をフェーズの開始のコミットと比べ、書き直したテストが設計書の挙げる変異を検出するか、古い名前への参照が残っていないか、および固定の乱数の種で行った学習の重みと損失が変更の前後で一致するかを判定する。

本記録では、テストが働くことを確かめるために本番コードへ一時的に入れる誤りを**変異**と呼ぶ。
学習の途中の状態を保存したファイルを**チェックポイント**、学習の入力のファイルがどれであったかの記録を**来歴**、重みを毎回少し小さくする正則化を**重み減衰**と呼ぶ。
作業の役割の呼び名（主エージェント、実装役、および差分のレビューを行う分析役）は、設計書の「前提の知識」節と「実装フェーズ」節に従う。

## コマンドライン

検証日は2026年12月28日（日本標準時）である。
コマンドは、作業ツリー`data/worktrees/test-audit-boundaries`で起動した[開発用のコンテナ](../../guides/dev-container.md)の中で実行した。
コンテナには、起動の後に`docker update --memory 14g --memory-swap 14g`でメモリの上限を付けた。

テストの全体は、次のコマンドで実行した。

```console
tools/train/zero/sync-env.sh
(cd tools/train/zero && uv run --frozen python -m tests.strict_run)
```

変異は、フェーズの終わりのコミットの`tools/train/zero`、`docs/measurements/alphazero-multi-gpu`、`scripts`、および`crates/minase/tests/fixtures`を一時ディレクトリへ取り出した複製に、`sed`で1つずつ入れ、複製の中で該当するテストのモジュールを実行した。

```console
sed -i -E '<変異の置換>' minase_zero/train.py
PYTHONPATH=$PWD uv run --frozen python -B -m unittest tests.test_train    # または tests.test_fabric、tests.test_training_options
```

学習の比較では、フェーズの開始のコミット`bc5216ad`の`tools/train/zero`を`git archive bc5216ad tools/train/zero`で一時ディレクトリへ取り出し、開始のコミットのコードと変更の後のコードのそれぞれで、次のスクリプトを同じコンテナの中で実行した。
初期の重みの乱数の種は23、学習と抽出の乱数の種はテストの補助`short_arguments`の既定値の42であり、スレッド数は1である。

```python
import json, sys
from pathlib import Path
from tempfile import TemporaryDirectory
import torch
from minase_zero.train import train_new
from tests.cli import isolated_cpu_fabric
from tests.training import save_initial, short_arguments, short_replay, train_config

torch.set_num_threads(1)
with TemporaryDirectory() as tmp:
    root = Path(tmp)
    out = root / "trained"
    args = short_arguments(save_initial(root / "initial.pt", seed=23), out, short_replay(root))
    with isolated_cpu_fabric():
        train_new(*train_config(args))
    summary = json.loads((out / "summary.json").read_text())
    model = torch.load(out / "checkpoint.pt", weights_only=True)["model"]
    losses = [point["training_losses"] for point in summary["learning_curve"]]
    torch.save((model, summary["training_losses"], losses), sys.argv[1])
```

```console
OMP_NUM_THREADS=1 MKL_NUM_THREADS=1 PYTHONPATH=$PWD uv run --frozen python run.py <出力先>
```

2つの出力は、モデルのキーの並び、各テンソルの型と形、および各テンソルのバイト列を比べ、最終の損失と学習曲線の損失の列を等値で比べた。

古い名前への参照は、次のコマンドで数えた。

```console
grep -rnwIE "_(parse|validate_batches|validate_resume_paths|validate_resume_file_info|validate_resume_sampling|counts|sampling_metadata|diagnostic_sets|file_provenance|environment|weight_decay_groups|update_order_digest|save_checkpoint|load_checkpoint)" tools/train/zero
```

## 対象

フェーズの開始のコミットは`bc5216ad18cef4c99b288920b1084235aa78d942`であり、フェーズの終わりのコミットは`0c32ad17fd2c26f58c4eb7f6fc426d8f76370e98`である。

| コミット | 項目 | 変更 |
|---|---|---|
| `18121f8c` | B25、B26 | 本番コードが呼び、テストも直接呼んでいる14個の関数の名前から、先頭の下線を外した。別名は残していない。再開のときの診断の順を固定していたテストは、2つのテストへ分けた。2つのテストは、再開のときにパスを照合する関数`validate_resume_paths`へ、来歴のパスだけが欠けた辞書と、設定のデータだけが欠けた辞書をそれぞれ直接渡す。 |
| `0c32ad17` | B25 | テストに、データを読むスレッドの数へ整数でない値を与える事例を足し、重み減衰の分類を確かめる比較を、パラメータの名前を整列した並びの比較に替えた。本番コードは変えていない。 |

14個の関数は、`__main__.py`の`parse`と、`train.py`の`validate_batches`、`validate_resume_paths`、`validate_resume_file_info`、`validate_resume_sampling`、`counts`、`sampling_metadata`、`diagnostic_sets`、`file_provenance`、`environment`、`weight_decay_groups`、`update_order_digest`、`save_checkpoint`、および`load_checkpoint`である。

項目B26は、設計書の決定Bについて利用者が2026年12月28日に選んだ選択肢(1)に従い、来歴のパスと設定のデータが両方欠けたときの診断の優先の順を契約にしない。

`docs/measurements/alphazero-multi-gpu/`の3つのスクリプト（`compare-validation.py`、`compile-gradients.py`、および`launch-vast.py`）は、現行のテスト（`tools/train/zero/tests/`の`test_compare_validation.py`、`test_compile.py`、および`test_runner.py`）が読み込む道具であり、古い名前を読み込んでいたので、主エージェントが読み込みと呼び出しの名前だけを新しい名前へ書き換えた。
[テスト運用の手引き](../../guides/testing-operations.md)は、この3つを`tools/train/zero`のテストが読むファイルとして挙げている。
ほかの測定記録に同梱されたスクリプトは、凍結した記録の一部であり、変えていない。

## 環境

検証は作業機`whitebase`で実行した。
CPUは1ソケット、物理20コア、論理20コアのIntel Core Ultra 7 265KFであり、物理メモリは約30 GiBである。
コンテナのイメージは`minase-dev:local`である。

同じ作業機では、無人で改善するループの実行`run-02`の評価の対局（同時対局数4）と、本作業のほかのフェーズのビルドとテストが並行して動いていた。
本フェーズの検査は結果が負荷に依存しない。

`sync-env.sh`は`tools/train/zero/mnsd_reader/Cargo.lock`の中の`minase`と`minase-core`の版の番号を書き換える。
この書き換えは本フェーズの変更と関係がないので、検査の後に元へ戻し、コミットに含めていない。

## 結果

### 変異による検出力の確認

設計書が挙げる7つの変異は、フェーズの終わりのコミットで主エージェントが入れ、すべて検証文の不一致で検出された。
同じ7つは、実装役も一時的な複製で確かめて検出を報告している。

| 項目 | 入れた変異 | 失敗したテスト |
|---|---|---|
| B25 | 整数でないバッチの数を受理する | `test_batch_is_divisible_by_microbatch_before_loading`（16.0と4の組、16と4.0の組） |
| B25 | 再開のときのパスの照合を除く | `test_resume_compares_original_path_strings`、`test_resume_paths_rejects_missing_config_data`、`test_resume_rejects_mismatched_file_metadata_without_writing` |
| B25 | 抽出の結果の記録から、ファイルごとの学習の局面数の欄を落とす | `test_sampling_digest_preserves_seed_and_selection_order` |
| B25 | 最終の診断から、対局の来歴の欄を落とす | `test_final_diagnostic_sets_use_the_selected_game_occurrences` |
| B25 | 重み減衰をかけない群のパラメータを、かける群へ分類する | `test_weight_decay_groups_decay_only_convolution_and_linear_weights`、`test_bidirectional_momentum_transfer_and_conv_linear_weight_only_decay` |
| B26 | 来歴のパスが欠けていても受理する | `test_resume_paths_rejects_missing_provenance_path` |
| B26 | 設定のデータが欠けていても受理する | `test_resume_paths_rejects_missing_config_data` |

差分のレビューの指摘を受けて足した2つの事例は、実装役が次の変異で確かめた。
データを読むスレッドの数の整数の検査を除く変異は`test_batch_is_divisible_by_microbatch_before_loading`が検出し、重み減衰をかける群に同じパラメータを2回入れる変異は`test_weight_decay_groups_decay_only_convolution_and_linear_weights`が検出した。

### 挙動を変えていないことの確認

固定の乱数の種で行った学習は、フェーズの開始のコミットのコードと変更の後のコードで、チェックポイントのモデルの36個のテンソル（要素の数の合計は45,121）がビット単位で一致した。
最終の損失（方策10.681407928466797、価値0.6914787292480469、対局結果の価値0.6783381104469299）と、学習曲線の3点の損失の列も完全に一致した。
実装役も同じ比較を行い、一致を報告している。

### テストと除いた項目

`tests.strict_run`は391件を実行し、失敗、エラー、および飛ばしたテストはいずれも0件であった。
14個の関数の古い名前への参照は、`tools/train/zero/`の下に0件である。

## 結論

フェーズ5は、項目B25の5つの変異と項目B26の2つの変異の検出、古い名前への参照が0件であること、および学習の重みと損失の一致によって、設計書のフェーズの完了の条件を満たした。
