"""Measure the trade-off between allowing the exchange and moving the bishop."""

import json
import runpy
import sys
from collections import Counter
from pathlib import Path
from statistics import median


def details(r, moves, api, match):
    board = api["parse_board"](api["START"])
    until = len(r["moves"])
    file, letter = api["SQ"].findall(r["options"][0])[0]
    target = (int(file), api["RANKS"].index(letter))
    for i, txt in enumerate((r["moves"] + moves)[: until + 2]):
        src, *path = [(int(a), api["RANKS"].index(b)) for a, b in api["SQ"].findall(txt)]
        k, side, promoted = board.pop(src)
        assert i % 2 == side
        if i == until and src == target:
            assert k == "b" and not promoted
            target = path[-1]
        if i == until + 1:
            assert board[target][0] == "b" and board[target][1] != side
            return target in path, (match["PLUS"] if promoted else match["NAMES"])[
                k
            ] == "VerticalMover"
        for p in path:
            if p in board:
                assert board.pop(p)[1] != side
        board[path[-1]] = (k, side, promoted or txt.endswith("+"))
    assert len(moves) == 1
    return False, False


def judge(folder, source, referee, module, checker, limit):
    choose = runpy.run_path(str(folder / "choose.py"))
    play = runpy.run_path(str(folder / "play.py"))
    stats = runpy.run_path(str(folder / "paired.py"))
    api = runpy.run_path(str(module))
    match = runpy.run_path(str(checker))
    cfg, data = play["read"](folder, source, choose)
    assert limit in cfg[0]["nodes"]
    replay = []
    results = []
    controls = Counter()
    differences = []
    groups = {
        "all": [],
        "lishogi": [],
        "JCSA": [],
        "attacked": [],
        "not_attacked": [],
        "captured_again": [],
    }
    for i, r in enumerate(data):
        case = {"key": r["key"], "cluster": r["cluster"], "under_attack": r["under_attack"]}
        assert details(r, [r["actual"], r["capture"]], api, match) == (True, True)
        for label in ("safe", "actual"):
            result, line = stats["load"](folder / str(limit), i, r, label, r["side"], limit)
            assert result["moves"][0] == r[label]
            taken, vertical = details(r, result["moves"], api, match)
            if label == "safe":
                assert not taken
            else:
                controls["lost_immediately"] += taken
                controls["vertical"] += taken and vertical
                case["captured_again"] = taken and vertical
            replay.append(line)
            case[label] = result
        best = r["parent"][4][0]
        controls["options"] += len(r["options"])
        controls["parent_safe"] += best in r["options"]
        controls["parent_actual"] += best == r["actual"]
        controls["parent_pick"] += best == r["safe"]
        a, b = [r["deep"][r[k]] for k in ("safe", "actual")]
        t, v = details(r, [r["actual"], b[4][0]], api, match)
        controls["predicted_loss"] += t
        controls["predicted_vertical"] += t and v
        controls["predicted_same"] += b[4][0] == r["capture"]
        diff = (choose["rank"](b) > choose["rank"](a)) - (choose["rank"](b) < choose["rank"](a))
        controls[{-1: "actual", 0: "tie", 1: "safe"}[diff]] += 1
        if a[0] == b[0] == "cp":
            differences.append(int(b[1]) - int(a[1]))
        groups["all"].append(case)
        assert r["rules"] in ("L1,L2,P0,P3,R1,E1,E3", "L0,P0,R1,E0")
        groups["JCSA" if r["rules"] == "L0,P0,R1,E0" else "lishogi"].append(case)
        groups["attacked" if r["under_attack"] else "not_attacked"].append(case)
        if case["captured_again"]:
            groups["captured_again"].append(case)
        results.append(case)
    stats["verify"](replay, referee)
    controls.update(cp=len(differences), median=median(differences))
    report = {"checks": controls}
    for name, rows in groups.items():
        if rows:
            report[name] = stats["pairs"](rows, "safe", "actual")
    with (folder / f"items-{limit}.json").open("x") as dst:
        json.dump(results, dst, separators=(",", ":"))
    print(json.dumps(report, allow_nan=False))


if __name__ == "__main__":
    judge(*map(Path, sys.argv[1:6]), int(sys.argv[6]))
