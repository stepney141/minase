"""無人で改善するループのコマンドライン入口。

サブコマンドは start、run、extend、finish、および status の5つであり、
すべての引数を非対話で受け取って runner.LoopRunner の各操作へ渡す。
既定の実行置き場 data/loop/ は、作業ツリーが git worktree の場合でも共有されるよう
git rev-parse --git-common-dir の親ディレクトリの下に解決する。
操作手順は docs/guides/loop.md に、進行主体を外部実行器とした設計判断は
docs/adr/drive-the-unattended-improvement-loop-from-an-external-runner-with-stateless-proposal-sessions.md にある。
"""

import argparse
import json
import os
from pathlib import Path
import subprocess
import sys

if __package__:
    from . import runner
else:
    import runner


def main(argv=None):
    parser = argparse.ArgumentParser(prog="loop")
    subcommands = parser.add_subparsers(dest="command", required=True)
    commands = {}
    for name in ("start", "run", "extend", "finish", "status"):
        command = subcommands.add_parser(name)
        command.add_argument("--name", required=True)
        command.add_argument("--repo-root", type=Path, default=Path.cwd())
        command.add_argument("--data-loop-dir", type=Path)
        commands[name] = command

    start = commands["start"]
    start.add_argument("--deadline", required=True)
    start.add_argument("--workstation-budget-hours", type=float, required=True)
    start.add_argument("--kind-limit", action="append", default=[])
    start.add_argument("--bench-cpu", type=int, required=True)
    start.add_argument("--colab-budget-cu", type=float, required=True)
    start.add_argument("--colab-gpu", choices=("L4", "A100", "G4"))
    start.add_argument("--vast-budget-usd", type=float, required=True)
    start.add_argument("--external-rl3-spent-usd", type=float, required=True)
    start.add_argument("--session-budget-usd", type=float, required=True)
    start.add_argument("--session-max-time-seconds", type=int, default=1800)
    start.add_argument("--session-max-cost-usd", type=float, default=2.0)
    start.add_argument("--notify-cmd")
    start.add_argument("--alphazero-root", type=Path)
    start.add_argument("--eval-file", type=Path, required=True)
    start.add_argument("--hachu-bin", required=True)
    start.add_argument("--clock-python", default=str(Path.home() / ".cache/minase-clock-lint/bin/python"))
    start.add_argument("--sysfs-cpus-path", default="/sys/devices/cpu_core/cpus")
    commands["run"].add_argument("--max-proposals", type=int)
    extend = commands["extend"]
    extend.add_argument("--deadline")
    extend.add_argument("--add-workstation-budget-hours", type=float, default=0)
    extend.add_argument("--add-colab-budget-cu", type=float, default=0)
    extend.add_argument("--add-vast-budget-usd", type=float, default=0)

    extend.add_argument("--add-session-budget-usd", type=float, default=0)

    args = vars(parser.parse_args(argv))
    action = args.pop("command")
    repo = args.pop("repo_root").resolve()
    data = args.pop("data_loop_dir")
    try:
        if data is None:
            git_dir = runner._git(repo, "rev-parse", "--path-format=absolute", "--git-common-dir")
            data = Path(git_dir).parent / "data/loop"
        if action == "start":
            limits = {}
            for limit in args.pop("kind_limit"):
                kind, hours = limit.split("=", 1)
                if kind in limits:
                    raise ValueError(f"duplicate kind limit: {kind}")
                limits[kind] = runner.ledger._amount(float(hours))
            args["kind_limits"] = limits
            if args["alphazero_root"] is not None:
                args["alphazero_root"] = os.path.abspath(args["alphazero_root"])
            args["eval_file"] = str(args["eval_file"].resolve())
            runner.LoopRunner.start(repo_root=repo, data_loop_dir=data, config=args)
        else:
            instance = runner.LoopRunner.load(repo_root=repo, data_loop_dir=data, name=args.pop("name"))
            result = getattr(instance, action)(**args)
            if action == "status":
                print(json.dumps(result, ensure_ascii=False, indent=2))
    except (OSError, ValueError, runner.LoopLockError, runner.colab_ops.ColabError, subprocess.CalledProcessError) as error:
        print(f"loop: {error}", file=sys.stderr)
        if isinstance(error, subprocess.CalledProcessError) and error.stderr:
            print(error.stderr.rstrip(), file=sys.stderr)
        return 1
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
