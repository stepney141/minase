"""Compare the release build with the same coefficient settings under tuning."""
from hashlib import sha256
from itertools import islice
from pathlib import Path
import re
import runpy
import subprocess
import sys


def search(exe, net, case, overrides):
    commands = ["usi", f"setoption name RuleSet value {params['rules']}",
                f"setoption name EvalFile value {net}"]
    commands.extend(f"setoption name Tune_{key} value {value}" for key, value in overrides.items())
    commands.extend(["isready", params["audit"]["position_command"](case).strip(),
                     "go nodes 400000", ""])
    p = subprocess.run([exe, "--protocol", "usi"], text=True, check=True, timeout=60,
                       input="\n".join(commands), capture_output=True)
    lines = p.stdout.splitlines()
    if (p.stderr or "error" in p.stdout.lower() or "readyok" not in lines
            or f"info string network_sha256 {net.stem}" not in lines):
        raise ValueError((p.stderr, lines[-4:]))
    declared = {k: tuple(map(int, (v, lo, hi))) for k, v, lo, hi in re.findall(
        r"^option name Tune_(\w+) type spin default (-?\d+) min (-?\d+) max (-?\d+)$",
        p.stdout, re.M)}
    if declared != (params["current"] if overrides else {}):
        raise ValueError((exe, "coefficient declarations"))
    pv = [re.sub(r" nps \d+ time \d+ ", " ", line)
          for line in lines if line.startswith("info depth ") and " nps " in line]
    if not pv or [int(s.split()[2]) for s in pv] != list(range(1, len(pv) + 1)):
        raise ValueError(lines[-3:])
    best, = [s for s in lines if s.startswith("bestmove ")]
    stop, = [s for s in lines if s.startswith("info string stop ")]
    if stop != "info string stop nodes":
        raise ValueError(stop)
    return pv, best


if __name__ == "__main__":
    _, source, tuning, release, network = sys.argv
    params = runpy.run_path(source)
    net = Path(network)
    if sha256(net.read_bytes()).hexdigest() != net.stem:
        raise ValueError(network)
    examples = params["audit"]["load"](params["run"])
    cases = [m[:i] for _, m, *_ in islice(examples, 0, 12, 2) for i in (70, 200)]
    if len(cases) != 12:
        raise ValueError(len(cases))
    for i, case in enumerate(cases, 1):
        reference = search(tuning, net, case, params["overrides"])
        candidate = search(release, net, case, {})
        if candidate != reference:
            raise ValueError((i, candidate, reference))
        pv, best = candidate
        print(i, len(case), pv[-1].split(" pv ")[0], best,
              sha256("\n".join(pv).encode()).hexdigest())
