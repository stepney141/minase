"""Compare complete iterations, including PV, with and without root tracing."""
import json
from pathlib import Path
import re
import runpy
import subprocess
import sys

RUN = Path("data/matches/nnue-halfkp-vm-gen3-evaluation-jcsa30-vs-gen3-stc")


def run(exe, net, moves, tuning):
    lines = ["setoption name RuleSet value lishogi", "setoption name Threads value 1",
             "setoption name USI_Hash value 256", f"setoption name EvalFile value {net}",
             "isready", "usinewgame", "position startpos moves " + " ".join(moves), "go depth 14"]
    if tuning is not None:
        lines.insert(0, "usi")
        lines[5:5] = [f"setoption name Tune_{k} value {v}" for k, v in tuning.items()]
    proc = subprocess.run([exe, "--protocol", "usi"], input="\n".join(lines) + "\n",
                          capture_output=True, text=True, check=True, timeout=120)
    out = proc.stdout.splitlines()
    if (f"info string network_sha256 {net.stem}" not in out or "readyok" not in out
            or "info string stop depth" not in out or not out[-1].startswith("bestmove ")
            or any("error" in s.lower() for s in out)):
        raise ValueError((net, out[-5:]))
    if tuning is not None:
        declared = {k: tuple(map(int, (v, lo, hi))) for k, v, lo, hi in re.findall(
            r"^option name Tune_(\w+) type spin default (-?\d+) min (-?\d+) max (-?\d+)$",
            proc.stdout, re.M)}
        if declared != expected:
            raise ValueError((exe, declared))
    normalized = [re.sub(r" nps \d+ time \d+ ", " ", line)
                  for line in out if line.startswith("info depth ")]
    if len(normalized) != 14:
        raise ValueError(out[-6:])
    return normalized + out[-1:], proc.stderr


def record(base, trace, dest, nets, tuning):
    for f in nets:
        net = Path(f)
        stem = dest / net.stem[:8]
        with stem.with_suffix(".games").open("x") as results, stem.with_suffix(".log").open("x") as log:
            for i in range(1, 65):
                pair = json.loads((RUN / "pairs" / f"{i:020}.json").read_text())
                moves = pair["opening"]["moves"] + [t["response"]["usi"]
                                                    for t in pair["games"][0]["turns"]]
                ply = 60 * ((i - 1) % 4 + 1) + ((i - 1) // 4 % 2)
                if pair["pair_number"] != i or len(moves) <= ply:
                    raise ValueError((i, ply))
                check, empty = run(base, net, moves[:ply], tuning)
                observed, detail = run(trace, net, moves[:ply], tuning)
                if check != observed or empty or not detail:
                    raise ValueError((i, ply, check[-2:], observed[-2:]))
                print(json.dumps(dict(i=i, ply=ply, observed=observed)), file=results, flush=True)
                log.write(detail)
                log.flush()
                if i % 8 == 0:
                    print(net.stem[:8], i, flush=True)


if __name__ == "__main__":
    mode, base, trace, dest, *nets = sys.argv[1:]
    if not nets:
        raise ValueError("supply evaluation files")
    if mode == "normal":
        record(base, trace, Path(dest), nets, None)
    elif mode == "tuning":
        params = runpy.run_path(str(Path(__file__).resolve().parent.parent /
                                    "direct-screlu-search-activation" / "activation.py"))
        expected = params["current"]
        vals = params["overrides"]
        keys = {"AspirationDelta", "AspirationScoreWidth", "AspirationGrowth"}
        if not keys.issubset(vals):
            raise ValueError(vals)
        for name, subset in (("current", set()), ("window", keys),
                             ("other", vals.keys() - keys), ("all", vals.keys())):
            record(base, trace, Path(dest) / name, nets,
                   {k: vals[k] for k in vals if k in subset})
    else:
        raise ValueError(mode)
