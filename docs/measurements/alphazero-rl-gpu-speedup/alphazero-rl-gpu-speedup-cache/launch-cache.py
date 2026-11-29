#!/usr/bin/env python3
"""vast.aiの機械を1台借り、ネットの出力のキャッシュの有無で自己対局の生成を交互に6回行う。

作業機で次のように起動する。
python3 launch-cache.py --offer ID --label LABEL --hours HOURS --root ROOT --salvage-dir /ABS/PATH \
  --cache-commit C1 --baseline-commit C0 --net <rootからの相対パス>

導入、削除、受け取り、および終了期限の扱いは、同じ設計書の測定の起動スクリプト
../alphazero-rl-gpu-speedup-before/launch-vast.pyの関数を使う。
導入は--cache-commitの書庫で行い、--baseline-commitの書庫は/workspace/src-baseに展開して、導入した環境でminaseだけをビルドする。
最初に、キャッシュなしの版で小さい生成を1回行い、TensorRTのエンジンを作ってキャッシュへ置く（測定しない）。
その後、シードs1、s2、s3の順に、各シードでキャッシュなし、キャッシュありの順に生成する。
生成の条件は3回目の強化学習の条件（開始局面initial、1手64回の探索、目標100万訓練局面、GPU 4枚に各4スレッド、
1スレッド128局）とし、投了の閾値は2回目の強化学習のサイクル101の較正値0.07とする。
出力は/workspace/az/gpu-speedup-cache/<baseline|cache>-<シード名>/と、その.outと.errに置き、
全工程の後の受け取りでsalvage-dirへ届く。受け取りと照合に成功した機械を削除する。
各生成は20秒ごとに状態を調べ、1回あたり40分を超えたら失敗として残りを行わず、受け取りへ進む。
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
common = launch.common

IMAGE = "nvidia/cuda:13.0.3-base-ubuntu24.04"
SEEDS = (("s1", 9_400_000_000), ("s2", 9_410_000_000), ("s3", 9_420_000_000))
GAMES = 3000
OUT_ROOT = "gpu-speedup-cache"


def arguments(argv):
    parser = argparse.ArgumentParser(description=__doc__, allow_abbrev=False)
    for name in ("offer", "label", "cache-commit", "baseline-commit", "net"):
        parser.add_argument(f"--{name}", required=True)
    parser.add_argument("--hours", type=launch.positive_hours, required=True)
    parser.add_argument("--root", type=Path, required=True)
    parser.add_argument("--salvage-dir", type=Path, required=True)
    options = parser.parse_args(argv)
    for name in ("cache_commit", "baseline_commit"):
        if re.fullmatch(r"[0-9a-f]{40}", getattr(options, name)) is None:
            parser.error(f"--{name.replace('_', '-')}には40桁の小文字の16進数字が必要です")
    options.root = options.root.absolute()
    if not (options.root / options.net).is_file():
        parser.error(f"rootの下にネットがありません: {options.net}")
    return options


def archive(tree, root, commit):
    path = root / "src" / f"minase-{commit}.tar"
    if not path.is_file():
        subprocess.run(["git", "-C", str(tree), "archive", "--format=tar", "-o", str(path), commit],
                       check=True, timeout=600)
    return path


def run_job(remote, name, command, limit, check_deadline):
    """背景で動かし、終了コードを返す。時間切れは例外にする。"""
    marker = f"/workspace/{name}.exit"
    script = (f"( {command} ); code=$?; printf '%s\\n' \"$code\" > {shlex.quote(marker + '.tmp')} && "
              + shlex.join(["mv", "--", marker + ".tmp", marker]))
    # ログは最後の受け取りで作業機へ届くように/workspace/azの下に置く。
    log = f"/workspace/az/{OUT_ROOT}/{name}.job.log"
    # mkdirを&&でつなぐと、背景化した並びの子シェルがSSHの標準出力を開いたまま残るので、行を分ける。
    pid = remote.shell(f"mkdir -p /workspace/az/{OUT_ROOT}\n"
                       f"setsid nohup bash -c {shlex.quote(script)} > {log} 2>&1 < /dev/null &\n"
                       "printf '%s\\n' \"$!\"", 60).strip()
    if re.fullmatch(rb"[1-9][0-9]*", pid) is None:
        raise ValueError(f"{name}: プロセスの番号を取得できません")
    poll = (f"if test -f {shlex.quote(marker)}; then cat {shlex.quote(marker)}; "
            f"elif kill -0 {pid.decode('ascii')} 2>/dev/null; then echo running; else echo failed; fi")
    end = time.monotonic() + limit
    while time.monotonic() < end:
        check_deadline()
        status = remote.shell(poll, 60).strip()
        if re.fullmatch(rb"[0-9]+", status):
            return int(status)
        if status != b"running":
            raise RuntimeError(f"{name}: 状態が不正です: {status!r}")
        time.sleep(20)
    raise RuntimeError(f"{name}: {limit}秒を超えました")


def selfplay(binary, out, net, commit, seed, games, target):
    return shlex.join([binary, "data", "zero-selfplay", "--output-dir", out, "--nn-model", net,
                       "--nn-backend", "tensorrt", "--generation-commit", commit, "--seed", str(seed),
                       "--start-position", "initial", "--games", str(games),
                       "--chunk-games", str((games + 19) // 20), "--target-positions", str(target),
                       "--simulations", "64", "--resign-threshold", "0.07", "--threads", "16",
                       "--devices", "4", "--games-per-thread", "128"])


def measure(remote, options, journal, check_deadline):
    prefix = ("cd /workspace/az && source /workspace/src/tools/train/zero/env.sh && "
              "export XDG_CACHE_HOME=/workspace/cache && ")
    binaries = {"baseline": "/workspace/src-base/target/release/minase",
                "cache": "/workspace/src/target/release/minase"}
    commits = {"baseline": options.baseline_commit, "cache": options.cache_commit}
    net = "/workspace/az/" + options.net
    code = run_job(remote, "warmup", prefix + selfplay(binaries["baseline"], f"{OUT_ROOT}/warmup", net,
                                                       commits["baseline"], 9_430_000_000, 64, 1000),
                   1800, check_deadline)
    journal.write("cache_measurement_warmup", exit_code=code)
    if code != 0:
        raise RuntimeError(f"warmup exited {code}")
    for seed_name, seed in SEEDS:
        for variant in ("baseline", "cache"):
            name = f"{variant}-{seed_name}"
            out = f"{OUT_ROOT}/{name}"
            command = (prefix + selfplay(binaries[variant], out, net, commits[variant], seed, GAMES, 1_000_000)
                       + f" > {shlex.quote(out + '.out')} 2> {shlex.quote(out + '.err')}")
            code = run_job(remote, name, command, 2400, check_deadline)
            journal.write("cache_measurement_run", run=name, seed=seed, exit_code=code)
            if code != 0:
                raise RuntimeError(f"{name} exited {code}")


def main(argv=None):
    options = arguments(sys.argv[1:] if argv is None else argv)
    tree = Path(subprocess.run(["git", "-C", str(SCRIPT_DIR), "rev-parse", "--show-toplevel"],
                               check=True, capture_output=True, text=True, timeout=60).stdout.strip())
    cache_archive = archive(tree, options.root, options.cache_commit)
    baseline_archive = archive(tree, options.root, options.baseline_commit)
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
        launch.setup(remote, cache_archive, check_deadline)
    except launch.FAILURES as error:
        # 導入前の機械にはrsyncがないことがあり、受け取るべき成果物もないので、そのまま削除する。
        launch.destroy(remote, journal, "setup_failed", error=str(error))
        return 1
    fields = {}
    try:
        common.run_timed(["scp", *common.ssh_options(port, "-P"), str(baseline_archive),
                          f"root@[{host}]:/workspace/"], 600)
        build = ("mkdir -p /workspace/src-base && tar -xf " + shlex.quote("/workspace/" + baseline_archive.name)
                 + " -C /workspace/src-base && source /workspace/src/tools/train/zero/env.sh && "
                 "cd /workspace/src-base && cargo +\"$RUST_TOOLCHAIN\" build --release --bin minase")
        code = run_job(remote, "build-baseline", build, 1800, check_deadline)
        if code != 0:
            raise RuntimeError(f"baseline build exited {code}")
        size = (options.root / options.net).stat().st_size
        remote.shell(shlex.join(["mkdir", "-p", "--", str(Path("/workspace/az") / Path(options.net).parent)]), 60)
        remote.rsync([options.root / options.net], f"{remote.address}:/workspace/az/{options.net}",
                     launch.transfer_timeout(size), "--protect-args")
        launch.verify_files(remote, options.root, [options.net], launch.transfer_timeout(size))
        journal.write("cache_measurement_ready")
        measure(remote, options, journal, check_deadline)
    except launch.FAILURES as error:
        fields["error"] = str(error)
        print(f"インスタンス {instance}: {error}", file=sys.stderr)
    journal.write("cache_measurement_finished", **fields)
    if not launch.salvage(remote, options.root, options.salvage_dir / str(instance) / "az", journal,
                          check_deadline, f"{OUT_ROOT}/none"):
        return 1
    return 1 if fields else 0


if __name__ == "__main__":
    sys.exit(main())
