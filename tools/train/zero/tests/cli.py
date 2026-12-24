"""実際のPythonサブプロセスで学習器を起動する試験用の共通処理。"""

from contextlib import redirect_stderr, redirect_stdout
import io
import json
import os
from pathlib import Path
import signal
import subprocess
import sys
import time
from unittest.mock import patch


ZERO = Path(__file__).resolve().parents[1]
COMMIT = "0123456789abcdef" * 2 + "01234567"


def environment() -> dict[str, str]:
    """CPUの試験を1スレッドに固定し、共用機の負荷を制限する。"""
    return {**os.environ, "OMP_NUM_THREADS": "1", "MKL_NUM_THREADS": "1"}


def command(arguments: list[str], world_size: int = 1) -> list[str]:
    """trainはtorchrunから、ほかのサブコマンドは通常のPythonから起動する。"""
    launcher = [sys.executable, "-m"]
    if arguments and arguments[0] == "train":
        launcher += ["torch.distributed.run", "--standalone", "--nproc-per-node", str(world_size), "-m"]
    return [*launcher, "minase_zero", *arguments]


def run_cli(arguments: list[str], world_size: int = 1) -> subprocess.CompletedProcess[str]:
    """指定した引数を実際のCLIへ渡し、終了コードと出力を回収する。"""
    return run_command(command(arguments, world_size))


def interrupt_after_checkpoint(arguments: list[str], ready: Path, world_size: int = 1) -> int:
    """SIGKILL the full torchrun tree once rank zero has committed an intermediate checkpoint."""
    launcher = command(arguments, world_size)
    launcher[launcher.index("minase_zero")] = "tests.checkpoint_worker"
    launcher.insert(launcher.index("tests.checkpoint_worker") + 1, str(ready))
    with ready.with_suffix(".log").open("w+") as log:
        process = subprocess.Popen(launcher, cwd=ZERO, env=environment(), stdout=log, stderr=log,
                                   start_new_session=True)
        try:
            deadline = time.monotonic() + 120
            while not ready.is_file():
                if process.poll() is not None or time.monotonic() >= deadline:
                    log.seek(0)
                    raise AssertionError("no committed intermediate checkpoint:\n" + log.read())
                time.sleep(0.01)
        except BaseException:
            if process.poll() is None:
                kill_training(process)
            raise
        return kill_training(process)


def invoke_main(main, arguments: list[str]) -> subprocess.CompletedProcess[str]:
    """Invoke a public CLI in-process with isolated arguments and output streams."""

    with (patch.object(sys, "argv", [main.__module__, *arguments]),
          redirect_stdout(io.StringIO()) as stdout, redirect_stderr(io.StringIO()) as stderr):
        try:
            code = main()
        except SystemExit as error:
            code = error.code
    return subprocess.CompletedProcess(arguments, code, stdout.getvalue(), stderr.getvalue())


def assert_cli_error(case, result: subprocess.CompletedProcess[str], reason: str) -> None:
    case.assertEqual(result.returncode, 1, result.stderr)
    errors = [line for line in result.stderr.splitlines() if line.startswith("minase_zero:")]
    case.assertEqual(len(errors), 1, result.stderr)
    case.assertIn(reason, errors[0])


def assert_single_cli_error(case, result: subprocess.CompletedProcess[str], reason: str) -> None:
    """A direct CLI invocation emits only one diagnostic, on stderr."""
    assert_cli_error(case, result, reason)
    case.assertEqual(len(result.stderr.splitlines()), 1, result.stderr)
    case.assertEqual(result.stdout, "")


def isolated_cpu_fabric():
    """Use a real single-device Fabric for cases that reject before distributed work."""
    from contextlib import nullcontext
    from lightning_fabric import Fabric
    from lightning_fabric.strategies import SingleDeviceStrategy
    import torch

    from minase_zero import train

    device = torch.device("cpu")
    fabric = Fabric(accelerator="cpu", devices=1, strategy=SingleDeviceStrategy(device=device))
    return patch.object(train, "training_fabric", return_value=nullcontext(fabric))


def run_command(arguments: list[str]) -> subprocess.CompletedProcess[str]:
    """ワーカーを含むプロセスグループを、制限時間超過や試験の中断時にも回収する。"""
    with subprocess.Popen(arguments, cwd=ZERO, env=environment(), stdout=subprocess.PIPE,
                          stderr=subprocess.PIPE, text=True, start_new_session=True) as process:
        try:
            stdout, stderr = process.communicate(timeout=180)
        except BaseException:
            kill_training(process)
            raise
        return subprocess.CompletedProcess(arguments, process.returncode, stdout, stderr)


def init_arguments(out: Path, seed: int) -> list[str]:
    """固定した小さなネットを作るための必須引数をすべて返す。"""
    return ["init", "--blocks", "1", "--channels", "16", "--seed", str(seed),
            "--out-dir", str(out), "--trainer-commit", COMMIT]


def train_arguments(
    initial: Path, out: Path, *, paths=("fixtures/zero-selfplay-small.mnsd",), latest=None,
    batch_size=16, micro_batch_size=4, checkpoint_steps=4, samples="latest",
    sample_multiplier=1, lr_schedule="constant", weight_decay_targets="all", seed=42,
) -> list[str]:
    """設計書の再開試験で使う1サイクル分の設定を返す。"""
    data_list = out.with_name(out.name + "-data.json")
    data_list.parent.mkdir(parents=True, exist_ok=True)
    data_list.write_text(json.dumps(list(map(str, paths))), encoding="utf-8")
    return [
        "train", "--init", str(initial), "--data-list", str(data_list),
        "--latest-data", *map(str, paths if latest is None else latest),
        "--out-dir", str(out), "--cycle", "1", "--seed", str(seed), "--batch-size", str(batch_size),
        "--micro-batch-size", str(micro_batch_size), "--replay-threads", "1", "--samples", str(samples),
        "--sample-multiplier", str(sample_multiplier),
        "--lr", "0.01", "--lr-schedule", str(lr_schedule),
        "--momentum", "0.9", "--weight-decay", "0.0001", "--weight-decay-targets", str(weight_decay_targets),
        "--clip-grad-norm", "10", "--value-lambda", "0.333", "--precision", "fp32",
        "--checkpoint-steps", str(checkpoint_steps), "--device", "cpu", "--trainer-commit", COMMIT,
    ]


def require_success(result: subprocess.CompletedProcess[str]) -> None:
    """試験の準備が失敗した場合も、子プロセスのエラーを隠さず失敗させる。"""
    if result.returncode != 0:
        raise AssertionError(f"exit={result.returncode}\n{result.stdout}\n{result.stderr}")


def set_training_data(arguments: list[str], files: list[str]) -> None:
    """CLIへ渡すJSON配列を指定したファイルの順に書く。"""
    Path(arguments[arguments.index("--data-list") + 1]).write_text(json.dumps(files), encoding="utf-8")


def kill_training(process: subprocess.Popen) -> int:
    """終了前に子孫を集め、別セッションのワーカーも止まったことを確かめる。"""
    processes = {}
    for entry in Path("/proc").iterdir():
        if not entry.name.isdigit():
            continue
        try:
            fields = (entry / "stat").read_text().rsplit(")", 1)[1].split()
        except (FileNotFoundError, ProcessLookupError):
            continue
        processes[int(entry.name)] = (int(fields[1]), int(fields[2]))
    descendants = {process.pid}
    pending = [process.pid]
    while pending:
        parent = pending.pop()
        for pid, (ppid, _) in processes.items():
            if ppid == parent:
                descendants.add(pid)
                pending.append(pid)
    groups = {process.pid}
    groups.update(pgid for pid, (_, pgid) in processes.items() if pid in descendants)
    for group in sorted(groups):
        try:
            os.killpg(group, signal.SIGKILL)
        except ProcessLookupError:
            pass
    code = process.wait(timeout=30)
    # 親を失った子孫も、収集済みのPIDで調べる。initの回収前のゾンビは実行を終えている。
    deadline = time.monotonic() + 5
    while True:
        surviving = []
        for pid in sorted(descendants):
            try:
                fields = Path(f"/proc/{pid}/stat").read_text().rsplit(")", 1)[1].split()
            except (FileNotFoundError, ProcessLookupError):
                continue
            if fields[0] not in ("Z", "X"):
                surviving.append(pid)
        if not surviving:
            break
        if time.monotonic() >= deadline:
            raise AssertionError(f"training processes survived SIGKILL: {surviving}")
        time.sleep(0.002)
    return code
