#!/usr/bin/env python3
"""vast.aiの機械を1台借り、学習器の前処理の変種と現行の学習器を、同じ更新列の学習で交互に測る。

作業機で次のように起動する。
python3 launch-prep.py --offer ID --label LABEL --hours HOURS --root ROOT --salvage-dir /ABS/PATH \
  --baseline <名前>=<40桁のコミット> --variant <名前>=<40桁のコミット> [--variant ...] \
  --checkpoint <rootからの相対パス> --data-list <rootからの相対パス> --latest-count <整数>

導入、削除、受け取り、および終了期限の扱いは、同じ設計書の測定の起動スクリプト
../alphazero-rl-gpu-speedup-before/launch-vast.pyの関数を使う。
導入は--baselineのコミットの書庫で行い、各変種の書庫は/workspace/src-<名前>に展開する。
変種の学習は、導入した環境のuvの環境で、PYTHONPATHに変種のtools/train/zeroを置いて動かす。
変種は学習器のPythonのファイルだけを変えるものに限る。
教師のファイルの列は--data-listのJSON配列で与え、その末尾の--latest-count個を最新のサイクルとする。
列のファイル、--checkpoint、および--data-listは、rootからの相対パスのまま/workspace/azへ送って照合する。
学習は、3回目の強化学習の条件（全体のバッチ256、ミクロバッチ64、bf16、コンパイルあり）で、
--samples 51200（200回の更新）、--checkpoint-steps 50、学習率0.01、シード20261128で行う。
3巡のそれぞれで、現行と各変種を1回ずつ、巡ごとに順序をずらして（1巡目は現行から、2巡目は次の変種から）行う。
各学習の出力は/workspace/az/gpu-speedup-prep/<名前>-r<巡>/とそのログにあり、全工程の後の受け取りでsalvage-dirへ届く。
受け取りと照合に成功した機械を削除する。各学習は30分を超えたら失敗として残りを行わず、受け取りへ進む。
"""

import argparse
import importlib.util
import json
from pathlib import Path
import re
import shlex
import subprocess
import sys
import tempfile
import time

SCRIPT_DIR = Path(__file__).resolve().parent
spec = importlib.util.spec_from_file_location(
    "speedup_launch", SCRIPT_DIR.parent / "alphazero-rl-gpu-speedup-before/launch-vast.py")
launch = importlib.util.module_from_spec(spec)
spec.loader.exec_module(launch)
spec = importlib.util.spec_from_file_location(
    "speedup_cache_launch", SCRIPT_DIR.parent / "alphazero-rl-gpu-speedup-cache/launch-cache.py")
cache_launch = importlib.util.module_from_spec(spec)
spec.loader.exec_module(cache_launch)
common = launch.common

IMAGE = "nvidia/cuda:13.0.3-base-ubuntu24.04"
OUT_ROOT = "gpu-speedup-prep"
ROUNDS = 3


def named_commit(text):
    name, separator, commit = text.partition("=")
    if not separator or re.fullmatch(r"[a-z][a-z0-9-]*", name) is None or re.fullmatch(r"[0-9a-f]{40}", commit) is None:
        raise argparse.ArgumentTypeError("<名前>=<40桁の小文字の16進数字>が必要です")
    return name, commit


def arguments(argv):
    parser = argparse.ArgumentParser(description=__doc__, allow_abbrev=False)
    for name in ("offer", "label", "checkpoint", "data-list"):
        parser.add_argument(f"--{name}", required=True)
    parser.add_argument("--hours", type=launch.positive_hours, required=True)
    parser.add_argument("--root", type=Path, required=True)
    parser.add_argument("--salvage-dir", type=Path, required=True)
    parser.add_argument("--latest-count", type=int, required=True)
    parser.add_argument("--baseline", type=named_commit, required=True)
    parser.add_argument("--variant", type=named_commit, action="append", required=True)
    options = parser.parse_args(argv)
    options.root = options.root.absolute()
    names = [options.baseline[0], *(name for name, _ in options.variant)]
    if len(set(names)) != len(names):
        parser.error("名前が重複しています")
    options.files = json.loads((options.root / options.data_list).read_text(encoding="utf-8"))
    if not 1 <= options.latest_count <= len(options.files):
        parser.error("--latest-countは1以上で教師のファイルの数以下にしてください")
    for name in (options.checkpoint, options.data_list, *options.files):
        if not (options.root / name).is_file():
            parser.error(f"rootの下にファイルがありません: {name}")
    return options


def train_command(options, name, commit, out, threads):
    source = "/workspace/src" if name == options.baseline[0] else f"/workspace/src-{name}"
    latest = options.files[-options.latest_count:]
    return ("cd /workspace/az && source /workspace/src/tools/train/zero/env.sh && "
            f"export XDG_CACHE_HOME=/workspace/cache PYTHONPATH={source}/tools/train/zero && "
            + shlex.join(["uv", "run", "--frozen", "--project", "/workspace/src/tools/train/zero",
                          "torchrun", "--standalone", "--nproc-per-node", "4", "-m", "minase_zero", "train",
                          "--init", options.checkpoint, "--data-list", options.data_list,
                          "--latest-data", *latest, "--out-dir", out + "/train", "--samples", "51200",
                          "--cycle", "107", "--seed", "20261128", "--batch-size", "256",
                          "--micro-batch-size", "64", "--lr", "0.01", "--momentum", "0.9",
                          "--weight-decay", "0.0001", "--clip-grad-norm", "10", "--value-lambda", "0.333",
                          "--precision", "bf16", "--checkpoint-steps", "50", "--device", "cuda",
                          "--replay-threads", str(threads), "--trainer-commit", commit])
            + f" > {shlex.quote(out + '.log')} 2>&1")


def main(argv=None):
    options = arguments(sys.argv[1:] if argv is None else argv)
    tree = Path(subprocess.run(["git", "-C", str(SCRIPT_DIR), "rev-parse", "--show-toplevel"],
                               check=True, capture_output=True, text=True, timeout=60).stdout.strip())
    archives = {name: cache_launch.archive(tree, options.root, commit)
                for name, commit in [options.baseline, *options.variant]}
    self_stop = int(time.time() + options.hours * 3600)
    with tempfile.NamedTemporaryFile(mode="w", encoding="utf-8", suffix=".sh") as onstart:
        onstart.write(common.onstart_prefix(self_stop))
        onstart.flush()
        instance = common.create(options.offer, options.label, Path(onstart.name), IMAGE, 100)
    journal = launch.Journal(options.root, instance)
    journal.write("created", offer=options.offer, label=options.label, image=IMAGE, disk_gb=100,
                  self_stop=self_stop, instance_info=launch.instance_snapshot(instance, 60))
    common.wait_running(instance, 900)
    host, port = common.ssh_address(instance, 600)
    common.wait_ssh(instance, host, port)
    remote = launch.Remote(instance, host, port)
    deadline = min(self_stop, launch.instance_snapshot(instance, 600)["end_date"])
    journal.write("deadline", deadline=deadline)
    stopped = False

    def check_deadline():
        nonlocal stopped
        if not stopped and time.time() >= deadline:
            stopped = True
            launch.stop_at_deadline(remote, journal)

    try:
        launch.setup(remote, archives[options.baseline[0]], check_deadline)
    except launch.FAILURES as error:
        launch.destroy(remote, journal, "setup_failed", error=str(error))
        return 1
    fields = {}
    try:
        for name, _ in options.variant:
            common.run_timed(["scp", *common.ssh_options(port, "-P"), str(archives[name]),
                              f"root@[{host}]:/workspace/"], 600)
            remote.shell(f"mkdir -p /workspace/src-{name} && tar -xf "
                         + shlex.quote("/workspace/" + archives[name].name) + f" -C /workspace/src-{name}", 600)
        names = [options.checkpoint, options.data_list, *options.files]
        size = sum((options.root / name).stat().st_size for name in names)
        with tempfile.NamedTemporaryFile() as manifest:
            manifest.write(("\0".join(names) + "\0").encode("utf-8"))
            manifest.flush()
            remote.rsync([f"{options.root}/"], f"{remote.address}:/workspace/az/", launch.transfer_timeout(size),
                         "--from0", "--files-from", manifest.name, "--protect-args")
        launch.verify_files(remote, options.root, names, launch.transfer_timeout(size))
        cpus = json.loads(remote.shell("python3 -c 'import os; print(len(os.sched_getaffinity(0)))'", 60))
        threads = max(1, cpus // 4)
        journal.write("prep_measurement_ready", replay_threads=threads)
        order = [options.baseline, *options.variant]
        for index in range(ROUNDS):
            rotated = order[index % len(order):] + order[:index % len(order)]
            for name, commit in rotated:
                run = f"{name}-r{index + 1}"
                out = f"{OUT_ROOT}/{run}"
                code = cache_launch.run_job(remote, f"prep-{run}",
                                            f"mkdir -p {OUT_ROOT} && " + train_command(options, name, commit, out, threads),
                                            1800, check_deadline)
                journal.write("prep_measurement_run", run=run, commit=commit, exit_code=code)
                if code != 0:
                    raise RuntimeError(f"{run} exited {code}")
    except launch.FAILURES as error:
        fields["error"] = str(error)
        print(f"インスタンス {instance}: {error}", file=sys.stderr)
    journal.write("prep_measurement_finished", **fields)
    if not launch.salvage(remote, options.root, options.salvage_dir / str(instance) / "az", journal,
                          check_deadline, f"{OUT_ROOT}/none"):
        return 1
    return 1 if fields else 0


if __name__ == "__main__":
    sys.exit(main())
