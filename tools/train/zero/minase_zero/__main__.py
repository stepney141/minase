"""初期化、学習、再開、および固定局面集の推論を明示した引数で実行する。

作業ディレクトリをtools/train/zeroにして、trainは`uv run --frozen torchrun --standalone --nproc-per-node N -m minase_zero train ...`で起動する。
ほかのサブコマンドは`uv run --frozen python -m minase_zero <サブコマンド>`で起動する。
引数はすべて既定値を持たない。

- init：--blocks、--channels、--seedのネットを作り、--out-dir（存在しないか空）へ書く。
- train（新しいサイクル）：--init（すべての更新を終えたチェックポイント）、--data-list（リプレイバッファの
  MNSDファイルの列を保存したUTF-8のJSON配列のファイル）、
  --latest-data（最新サイクルのファイルの列で、読み込んだ配列の末尾と一致する）、
  --samples（latestなら最新サイクルの訓練局面数に倍率を掛けた数、正の整数ならその数を抽出する）、
  --out-dir（存在しないか空）、--cycle、--seed、--batch-size（全体のバッチ）、--micro-batch-size、--lr、
  --lr-schedule（constantかcosine）、--sample-multiplier（抽出数の倍率）、
  --momentum、--weight-decay、--weight-decay-targets（allかweights）、--clip-grad-norm、--value-lambda、--precision（bf16かfp32）、
  --checkpoint-steps、--device（cudaかcpu）、--replay-threads、--trainer-commit（40桁の16進数字）。
- train --resume <出力先> --device --replay-threads --lr：学習率を保存値と照合し、チェックポイントの設定で学習を続ける。
- export-onnx：--checkpointからONNXだけを--outへ書き出す。
- fixture-eval：--checkpoint、--onnx、--fixture、--out。
- external-eval：--checkpoint、--data（探索なしの検証用MNSD 1ファイル）、--device、--out。
- seed-ledger：--ledger（既存の台帳）、--name、--seed、--games。
- resign-calibration：--summary（過去の全サイクルの生成器の集計を古い順に並べた列）から、閾値、64個の推定、対局数をJSONで出す。
- run-cycles：--machine colab|vastで指定した機械で生成、学習、照合を順に実行し、NASへ受け取る。
  colabでは--sessionと--cycle-cu、vastでは--vast-instanceを必須とし、ほかの種類の機械の引数は指定できない。
  --threads-per-gpuでGPUあたりの生成スレッド数、--replay-buffer-gamesでリプレイバッファの対局数の上限を指定する。
  --generation-commitと--trainer-commitで生成と学習のコミットを指定する。
  過去の集計から投了の閾値を毎サイクル計算し、--start-positionはinitialかshuffled-setupを指定する。
  --lr-schedule、--sample-multiplier、--weight-decay-targets、--micro-batch-sizeは必須とする。
  引数と再開の契約はrunner.pyにある。

引数の誤りと実行時の条件違反は、標準エラーの1行と終了コード1で報告する。
出力先と学習の契約はtrain.pyのdocstringにある。
"""

import argparse
import json
from pathlib import Path
import pickle
import sys

from .external import external_eval
from .rl import register_seed_range, resign_calibration
from .runner import Options, Remote, Runner, add_arguments
from .train import export_checkpoint, fixture_eval, initialize, resume, train_new


class _Parser(argparse.ArgumentParser):
    def error(self, message: str) -> None:
        raise ValueError(message)


def _samples(value: str) -> str | int:
    if value == "latest":
        return value
    try:
        count = int(value)
    except ValueError:
        raise argparse.ArgumentTypeError("samples must be 'latest' or a positive integer") from None
    if count <= 0:
        raise argparse.ArgumentTypeError("samples must be 'latest' or a positive integer")
    return count


def _parse(argv: list[str]) -> argparse.Namespace:
    parser = _Parser(description=__doc__, allow_abbrev=False)
    commands = parser.add_subparsers(dest="command", required=True)
    init = commands.add_parser("init", allow_abbrev=False)
    for name in ("blocks", "channels", "seed"):
        init.add_argument(f"--{name}", type=int, required=True)
    init.add_argument("--out-dir", type=Path, required=True)
    init.add_argument("--trainer-commit", required=True)

    train = commands.add_parser("train", allow_abbrev=False)
    train.add_argument("--device", choices=("cuda", "cpu"), required=True)
    train.add_argument("--replay-threads", type=int, required=True)
    train.add_argument("--lr", type=float, required=True)
    resuming = bool(argv) and argv[0] == "train" and any(
        arg == "--resume" or arg.startswith("--resume=") for arg in argv[1:]
    )
    if resuming:
        train.add_argument("--resume", type=Path, required=True)
    else:
        train.add_argument("--init", required=True)
        train.add_argument("--data-list", type=Path, required=True)
        train.add_argument("--latest-data", nargs="+", required=True)
        train.add_argument("--samples", type=_samples, required=True)
        train.add_argument("--lr-schedule", choices=("constant", "cosine"), required=True)
        train.add_argument("--sample-multiplier", type=int, required=True)
        train.add_argument("--weight-decay-targets", choices=("all", "weights"), required=True)
        train.add_argument("--out-dir", type=Path, required=True)
        for name in ("cycle", "seed", "batch-size", "micro-batch-size", "checkpoint-steps"):
            train.add_argument(f"--{name}", type=int, required=True)
        for name in ("momentum", "weight-decay", "clip-grad-norm", "value-lambda"):
            train.add_argument(f"--{name}", type=float, required=True)
        train.add_argument("--precision", choices=("bf16", "fp32"), required=True)
        train.add_argument("--trainer-commit", required=True)

    export = commands.add_parser("export-onnx", allow_abbrev=False)
    for name in ("checkpoint", "out"):
        export.add_argument(f"--{name}", type=Path, required=True)

    fixture = commands.add_parser("fixture-eval", allow_abbrev=False)
    for name in ("checkpoint", "onnx", "fixture", "out"):
        fixture.add_argument(f"--{name}", type=Path, required=True)

    external = commands.add_parser("external-eval", allow_abbrev=False)
    for name in ("checkpoint", "data", "out"):
        external.add_argument(f"--{name}", type=Path, required=True)
    external.add_argument("--device", choices=("cuda", "cpu"), required=True)

    ledger = commands.add_parser("seed-ledger", allow_abbrev=False)
    ledger.add_argument("--ledger", type=Path, required=True)
    ledger.add_argument("--name", required=True)
    for name in ("seed", "games"):
        ledger.add_argument(f"--{name}", type=int, required=True)

    calibration = commands.add_parser("resign-calibration", allow_abbrev=False)
    calibration.add_argument("--summary", type=Path, nargs="+", required=True)
    add_arguments(commands.add_parser("run-cycles", allow_abbrev=False))
    return parser.parse_args(argv)


def main() -> int:
    """引数と実行時の条件違反を標準エラーの1行と終了コード1に変換する。"""
    try:
        args = vars(_parse(sys.argv[1:]))
        command = args.pop("command")
        if command == "init":
            initialize(**args)
        elif command == "export-onnx":
            print(json.dumps(export_checkpoint(**args), allow_nan=False))
        elif command == "fixture-eval":
            fixture_eval(**args)
        elif command == "external-eval":
            external_eval(**args)
        elif command == "seed-ledger":
            print(json.dumps(register_seed_range(**args), ensure_ascii=False, allow_nan=False))
        elif command == "resign-calibration":
            print(json.dumps(resign_calibration(**args), allow_nan=False))
        elif command == "run-cycles":
            options = Options(**args)
            Runner(options, Remote(options.session, options.colab_config)).run()
        elif "resume" in args:
            resume(args["resume"], args["device"], args["replay_threads"], args["lr"])
        else:
            out_dir = args.pop("out_dir")
            train_new(args, out_dir)
    except (OSError, ValueError, KeyError, IndexError, TypeError, RuntimeError,
            EOFError, OverflowError, pickle.UnpicklingError) as error:
        print("minase_zero: " + " ".join(str(error).split()), file=sys.stderr)
        return 1
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
