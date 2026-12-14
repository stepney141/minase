"""Compare complete iterative-deepening results, then inspect the unfinished pass."""
import json
from pathlib import Path
import re
import subprocess
import sys
from time import monotonic

PATTERN = re.compile(r"info depth (\d+) score (cp|mate) ([+-]?\d+) nodes (\d+) nps \d+ time \d+ pv (.*)")


def run(engine, net, pos, limit, path):
    lines = ["setoption name RuleSet value lishogi", "setoption name Threads value 1",
             "setoption name USI_Hash value 256", f"setoption name EvalFile value {net}",
             "setoption name ResignValue value 99999", "isready", "usinewgame",
             "position startpos moves " + " ".join(pos), "go " + limit]
    start = monotonic()
    with path.with_suffix(".log").open("x") as out:
        proc = subprocess.run([engine, "--protocol", "usi"], input="\n".join(lines)+"\n",
                              stdout=subprocess.PIPE, stderr=out, text=True, check=True)
    path.with_suffix(".txt").write_text(proc.stdout)
    observed = proc.stdout.splitlines()
    assert "info string network_sha256 " + net.stem in observed
    assert "readyok" in observed and observed[-1].startswith("bestmove ")
    assert all("error" not in x.lower() for x in observed)
    values = []
    for msg in observed:
        if msg.startswith("info depth "):
            depth, unit, score, nodes, pv = PATTERN.fullmatch(msg).groups()
            assert int(depth) == len(values)+1
            values.append([int(depth), unit, score, int(nodes), pv])
    stop, = [msg for msg in observed if msg.startswith("info string stop ")]
    best = observed[-1].split()[1]
    assert values[-1][-1].split()[0] == best
    print(path.name, round(monotonic()-start, 3), stop, best, values[-1][:4], flush=True)
    return dict(stop=stop, best=best, depths=values)


def history():
    base = Path("data/matches/direct-screlu-evaluation-corrected-vs-v260-stc")
    pair = json.loads((base/"pairs/00000000000000000124.json").read_bytes())
    turns = pair["games"][1]["turns"]
    assert turns[372]["response"]["usi"] == "4e3f4f"
    return pair["opening"]["moves"] + [t["response"]["usi"] for t in turns[:372]]


def main(exe, net, out, name, limit, *extra):
    out.mkdir(exist_ok=True)
    result = run(exe, net, history()+list(extra), limit, out/name)
    with (out/(name+".json")).open("x") as f:
        print(json.dumps(result), file=f)


if __name__ == "__main__":
    main(*map(Path,sys.argv[1:4]), *sys.argv[4:])
