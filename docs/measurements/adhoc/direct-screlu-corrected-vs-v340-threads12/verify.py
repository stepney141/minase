"""Check measurement-only thread defaults and restore single-worker behavior explicitly."""
import json
import re
import subprocess
import sys
from pathlib import Path


def check(bin_path, net, config, game, limit):
    commands = ["usi", "setoption name RuleSet value lishogi",
                f"setoption name EvalFile value {net}", "setoption name USI_Hash value 256"]
    if config:
        commands.append("setoption name Threads value 1")
    commands += ["isready", "usinewgame", "position startpos moves " + " ".join(game),
                 "go " + limit, ""]
    p = subprocess.run([bin_path, "--protocol", "usi"], input="\n".join(commands),
                       capture_output=True, timeout=40, check=True, text=True)
    if p.stderr or 'error' in p.stdout.lower() or "readyok" not in p.stdout:
        raise RuntimeError((p.stdout[-250:],p.stderr))
    if "info string network_sha256 " + net.stem not in p.stdout:
        raise RuntimeError(net)
    names = re.findall("^option name Threads type spin default (\\d+) ",p.stdout,re.M)
    table = [re.sub(" nps [0-9]+ time [0-9]+ ", " ", x) for x in p.stdout.splitlines()
             if x.startswith(("info depth ", "info string stop ", "bestmove "))]
    if (len(table) < 3 or not table[-1].startswith("bestmove ")
            or table[-2] != "info string stop " + limit.split()[0]):
        raise RuntimeError(table[-3:])
    return names, table


def main():
    p = Path("data/matches/direct-screlu-evaluation-placement-corrected/pairs")
    inputs = []
    for i in (1,2,3):
        pair=json.loads((p / f"{i:020}.json").read_text())
        for j,g in enumerate(pair["games"]):
            line=pair["opening"]["moves"]+[t["response"]["usi"] for t in g["turns"]]
            inputs.append(line[:(64,145)[(i+j)%2]])
    for base, new, net in [
            ('target/match-cache/e057548780ba86738fd1c25bcd67ab24b49b7430/minase', '/home/stepney141/board-games/minase/data/worktrees/direct-screlu-corrected-vs-v340-threads12-candidate/target/release/minase', '/home/stepney141/board-games/minase/data/direct-screlu-evaluation/d7a1edb63e8acab062eb24cc52fb137a610ffc8a94243c7a75f42c89e13f5451.bin'),
            ('target/match-cache/f4f03a344d6811dc07ab7960f8bb1f944767b31b/minase', '/home/stepney141/board-games/minase/data/worktrees/direct-screlu-corrected-vs-v340-threads12-baseline/target/release/minase', '/mnt/synology_nas/minase/nnue/nets/415020879b9086772acb168397dfa406a1432350c151f87b635b3f271153d1a9.bin')]:
        for i, moves in enumerate(inputs):
            default, reference = check(base,Path(net),False,moves,"nodes 80000")
            modified, actual = check(new,Path(net),True,moves,"nodes 80000")
            if (default,modified) != (["1"],["12"]) or reference!=actual:
                raise ValueError((i,default,modified,reference[-3:],actual[-3:]))
            print(i, net.split("/")[-1][:8], reference[-1], 'exact')
        print('native',check(new,Path(net),False,inputs[-1],"depth 10")[1][-1])


if __name__=="__main__":
    main()
