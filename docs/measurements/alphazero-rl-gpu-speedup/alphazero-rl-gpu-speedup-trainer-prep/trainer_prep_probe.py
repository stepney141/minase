"""学習器の入力の組み立てを除いた場合に学習が速くなる上限を、借りた機械の複数GPUで測る。

torchrunで起動し、学習器と同じDDP、コンパイル、bf16、SGD、勾配のクリップで、
同じ抽出の順序の更新列を、通常の学習と、入力を前もって組み立ててGPUに置いた学習とで交互に回す。
前もって組み立てるのは、train._batchが順伝播の前に作る入力の面、疎な方策、対局結果、および根の価値である。
各回の前に重みと最適化器の状態を初期の値へ戻し、各回の更新列の経過時間を全ランクで集め、最も遅いランクの値を使う。
2つの方式は同じ入力を同じ順で計算するので、各回の損失の和も記録して一致を確かめる。

使い方（借りた機械の/workspace/azで）:
uv run --frozen --project /workspace/src/tools/train/zero torchrun --standalone --nproc-per-node 4 \
  trainer_prep_probe.py --init <checkpoint.pt> --selfplay-dirs <古い順の生成の出力...> \
  --replay-buffer-games 40000 --updates 200 --warmup 10 --rounds 3 --replay-threads <C÷4> --seed 1 --out <JSON>
"""

import argparse
from contextlib import nullcontext
import copy
import json
from pathlib import Path
import platform
import statistics
import sys
import time

import numpy as np
import torch

from minase_zero import train
from minase_zero.data import read_replay_buffer
from minase_zero.encoding import encode_planes, policy_mask

BATCH_SIZE = 256
MICRO_BATCH_SIZE = 64
CONFIG = {"batch_size": BATCH_SIZE, "micro_batch_size": MICRO_BATCH_SIZE, "lr": 0.01, "momentum": 0.9,
          "weight_decay": 0.0001, "clip_grad_norm": 10.0, "value_lambda": 0.333, "precision": "bf16"}


def arguments() -> argparse.Namespace:
    parser = argparse.ArgumentParser(description=__doc__, allow_abbrev=False)
    parser.add_argument("--init", type=Path, required=True)
    parser.add_argument("--selfplay-dirs", type=Path, nargs="+", required=True)
    for name in ("replay-buffer-games", "updates", "warmup", "rounds", "replay-threads", "seed"):
        parser.add_argument(f"--{name}", type=int, required=True)
    parser.add_argument("--out", type=Path, required=True)
    options = parser.parse_args()
    if min(options.replay_buffer_games, options.updates, options.warmup, options.rounds,
           options.replay_threads) < 1 or options.warmup > options.updates or options.seed < 0:
        parser.error("counts must be positive, warmup must not exceed updates, and seed must be nonnegative")
    return options


def replay_files(directories: list[Path], cap: int) -> tuple[list[str], list[str], int]:
    """新しい生成からさかのぼり、対局数の合計が上限以内に収まる生成のファイルを古い順に返す。"""
    chosen, games = [], 0
    for directory in reversed(directories):
        summary = json.loads((directory / "summary.json").read_text(encoding="utf-8"))
        if games + summary["games"] > cap:
            break
        games += summary["games"]
        chosen.append([str(directory / name) for name in summary["training_files"]])
    if not chosen:
        raise ValueError("the newest generation alone exceeds replay-buffer-games")
    return [name for files in reversed(chosen) for name in files], chosen[0], games


def main() -> None:
    options = arguments()
    files, latest, games = replay_files(options.selfplay_dirs, options.replay_buffer_games)
    with train.training_fabric("cuda", "bf16") as fabric:
        rank, world = fabric.global_rank, fabric.world_size
        if (BATCH_SIZE // MICRO_BATCH_SIZE) % world:
            raise ValueError("the microbatch count must be a multiple of WORLD_SIZE")
        device = fabric.device
        data, _, selected, retained = read_replay_buffer(
            files, latest, options.seed, samples=BATCH_SIZE * options.updates, rank=rank, world_size=world,
            batch_size=BATCH_SIZE, micro_batch_size=MICRO_BATCH_SIZE, replay_threads=options.replay_threads)
        state = train._load_checkpoint(options.init)
        network = train._model(state).train()
        mask = torch.from_numpy(policy_mask()).to(device)
        optimizer = torch.optim.SGD(network.parameters(), lr=CONFIG["lr"], momentum=CONFIG["momentum"],
                                    weight_decay=CONFIG["weight_decay"], nesterov=True)
        model, optimizer = fabric.setup(train.compile_training(network), optimizer, _reapply_compile=False)
        if state["optimizer"] is not None:
            optimizer.load_state_dict(state["optimizer"])
            for group in optimizer.param_groups:
                group.update(lr=CONFIG["lr"], momentum=CONFIG["momentum"], weight_decay=CONFIG["weight_decay"],
                             dampening=0, nesterov=True)
        indices = np.flatnonzero(~data.validation)
        assigned = selected[:options.updates * BATCH_SIZE].reshape(
            options.updates, BATCH_SIZE // MICRO_BATCH_SIZE, MICRO_BATCH_SIZE)[:, rank::world]
        order = indices[np.searchsorted(retained, assigned)]
        initial_model = copy.deepcopy(network.state_dict())
        initial_optimizer = copy.deepcopy(optimizer.state_dict())

        prebuilt = []
        for step_batches in order:
            for batch in step_batches:
                boards, sides, lions = (torch.from_numpy(array[batch]).to(device)
                                        for array in (data.boards, data.sides, data.lions))
                prebuilt.append((batch.copy(), encode_planes(boards, sides, lions),
                                 train._policy_batch(data, batch, device),
                                 torch.from_numpy(data.results[batch]).to(device),
                                 torch.from_numpy(data.values[batch].astype(np.float32)).to(device)))
        torch.cuda.synchronize()
        normal_batch = train._batch
        cursor = iter(())

        def prebuilt_batch(forward, _data, batch, _device, config):
            expected, inputs, policy, results, values = next(cursor)
            if not np.array_equal(expected, batch):
                raise AssertionError("prebuilt microbatch order differs from the update sequence")
            with torch.autocast("cuda", dtype=torch.bfloat16) if config["precision"] == "bf16" else nullcontext():
                logits = forward(inputs)
            return logits, policy, results, values

        def run(mode: str, updates: int) -> tuple[float, list[float]]:
            nonlocal cursor
            network.load_state_dict(initial_model)
            # load_state_dictは同じ機器と型の状態を複写せずに参照するので、毎回複製を渡して初期の状態を守る。
            optimizer.load_state_dict(copy.deepcopy(initial_optimizer))
            train._batch = prebuilt_batch if mode == "prebuilt" else normal_batch
            cursor = iter(prebuilt)
            sums = torch.zeros(len(train.LOSS_NAMES), dtype=torch.float64, device=device)
            torch.cuda.synchronize()
            fabric.barrier()
            started = time.perf_counter()
            for step in range(updates):
                losses = train.accumulate_gradients(fabric, model, optimizer, data, order[step], CONFIG, mask, step)
                torch.nn.utils.clip_grad_norm_(model.parameters(), CONFIG["clip_grad_norm"], error_if_nonfinite=True)
                optimizer.step()
                sums += losses.double()
            torch.cuda.synchronize()
            elapsed = time.perf_counter() - started
            train._batch = normal_batch
            seconds = fabric.all_gather(torch.tensor(elapsed, dtype=torch.float64, device=device))
            return seconds.tolist(), sums.tolist()

        for mode in ("normal", "prebuilt"):
            run(mode, options.warmup)
        rounds = []
        for _ in range(options.rounds):
            for mode in ("normal", "prebuilt"):
                seconds, losses = run(mode, options.updates)
                rounds.append({"mode": mode, "seconds": max(seconds), "seconds_per_rank": seconds,
                               "loss_sums": dict(zip(train.LOSS_NAMES, losses, strict=True))})
                if rank == 0:
                    print(json.dumps(rounds[-1]), file=sys.stderr, flush=True)
        if rank == 0:
            medians = {mode: statistics.median(row["seconds"] for row in rounds if row["mode"] == mode)
                       for mode in ("normal", "prebuilt")}
            result = {
                "init": str(options.init), "files": len(files), "games": games, "latest_files": len(latest),
                "updates": options.updates, "warmup": options.warmup, "rounds": options.rounds,
                "config": CONFIG, "world_size": world, "replay_threads": options.replay_threads,
                "seed": options.seed, "gpu": torch.cuda.get_device_name(device),
                "torch": torch.__version__, "python": platform.python_version(),
                "results": rounds, "median_seconds": medians,
                "upper_bound_fraction": (medians["normal"] - medians["prebuilt"]) / medians["normal"],
            }
            options.out.parent.mkdir(parents=True, exist_ok=True)
            options.out.write_text(json.dumps(result, indent=2) + "\n", encoding="utf-8")


if __name__ == "__main__":
    main()
