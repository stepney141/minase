"""Run each position cold, then play both first moves out under each follower."""

import json
import runpy
import sys
from contextlib import ExitStack
from hashlib import sha256
from pathlib import Path
from subprocess import run

HERE = Path(__file__).resolve().parent
PROBE = runpy.run_path(str(HERE / "probe.py"))
CASES = runpy.run_path(str(HERE / "cases.py"))
LIMIT = 20_000


def replay(api, binaries, net, folder, rows):
    records = []
    history = [PROBE["OPENING"] + " 7j8i7j 5f6f"]
    history.extend(" ".join(r[-1] + r[4:6]) for r in rows)
    checked = run(
        [folder / "judge/target/release/occurrences"],
        text=True,
        input="\n".join(history) + "\n",
        capture_output=True,
        check=True,
    )
    checks = [json.loads(s) for s in checked.stdout.splitlines()]
    assert checks[0]["sfen"] == PROBE["SFEN"] and checks[0]["count"] == 2
    assert not any(c["same"] for c in checks[1:])
    example = [PROBE["example"](api, binary, net) for binary in binaries]
    for old, new in zip(*example, strict=True):
        assert old["limit"] == new["limit"] and old["bare"] == new["bare"]
        assert old["full"]["move"] == "7j8i7j" and win_in_one(old["full"])
    for i, (row, check) in enumerate(zip(rows, checks[1:], strict=True), 1):
        tag, n, leg, j, move, reply, prefix = row
        limit = {"d57": 20_000, "d58": 80_000}[tag]
        commands = ["startpos moves " + " ".join(prefix), "sfen " + check["sfen"]]
        old, new, bare = (
            PROBE["query"](api, binary, net, pos, limit)
            for binary, pos in [
                (binaries[0], commands[0]),
                (binaries[1], commands[0]),
                (binaries[0], commands[1]),
            ]
        )
        assert old[1] == new[1] == bare[1]
        assert old[0]["move"] == move and win_in_one(old[0])
        assert check["count"] in (2, 3) and not win_in_one(new[0])
        records.append(
            {
                "id": i,
                "pair": n,
                "leg": leg,
                "offset": j,
                "reply": reply,
                "prefix": prefix,
                "limit": limit,
                "count": check["count"],
                "period": check["period"],
                "lines": [old[0], new[0]],
                "absent": bare[0],
            }
        )
    return {"example": example, "origin": checks[0], "rows": records}


def win_in_one(info):
    return info["unit"] == "cp" and info["score"] == 29742


def play_out(api, play, binary, net, prefix, choice):
    # After the forced move the opponent searches first. Save the next search by the mover.
    early = []

    def read(proc, end):
        lines = api["read"](proc, end)
        if end == "bestmove " and len(early) < 2:
            early.append(PROBE["result"](lines, LIMIT))
        return lines

    with ExitStack() as stack:
        players = [stack.enter_context(PROBE["engine"](api, binary, net)) for _ in range(2)]
        game = play({**api, "read": read}, players, prefix, [choice], LIMIT, PROBE["RULES"])
    assert len(early) == min(2, len(game["moves"]) - 1)
    if len(early) == 2:
        game["next"] = early[1]
    return game


def follow(api, play, binaries, net, folder, lo, hi):
    assert 1 <= lo < hi <= 105
    records = json.loads((folder / "roots.json").read_bytes())["rows"]
    out = folder / "played"
    out.mkdir(exist_ok=True)
    for i in range(lo, hi):
        if (out / f"{i:03}.json").exists():
            raise FileExistsError(out / f"{i:03}.json")
    for i in range(lo, hi):
        row = records[i - 1]
        assert row["id"] == i
        choices = list(dict.fromkeys(x["move"] for x in row["lines"]))
        games = [
            [play_out(api, play, follower, net, row["prefix"], choice) for follower in binaries]
            for choice in choices
        ]
        with (out / f"{i:03}.json").open("x") as f:
            json.dump(games, f, separators=(",", ":"))
        print(i, len(choices), [g["status"] for pair in games for g in pair], flush=True)


if __name__ == "__main__":
    adhoc, net, base, change, folder = map(Path, sys.argv[1:6])
    programs = [base, change]
    api = runpy.run_path(str(adhoc / "direct-screlu-resignation/replay.py"))
    if len(sys.argv) == 6:
        payload = (folder / "cases.jsonl").read_bytes()
        assert sha256(payload).hexdigest() == CASES["EXPECTED"]
        evidence = replay(api, programs, net, folder, [json.loads(x) for x in payload.splitlines()])
        evidence["binaries"] = [sha256(f.read_bytes()).hexdigest() for f in programs]
        with (folder / "roots.json").open("x") as f:
            json.dump(evidence, f, separators=(",", ":"))
    else:
        lower, upper = map(int, sys.argv[6:])
        assert json.loads((folder / "roots.json").read_bytes())["binaries"] == [
            sha256(f.read_bytes()).hexdigest() for f in programs
        ]
        procedure = runpy.run_path(str(adhoc / "direct-screlu-opening-files/continue.py"))
        follow(api, procedure["play"], programs, net, folder, lower, upper)
