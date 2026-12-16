"""Select registered human games and validate both positions using the referee."""
import hashlib
import json
import subprocess
import sys
from collections import Counter
from pathlib import Path

SIDES = ("sente", "gote")


def cases(file):
    ids = set()
    for line in file.read_text().splitlines():
        g = json.loads(line)
        if "initialSfen" in g or not g.get("moves") or g["variant"] != "chushogi":
            continue
        players = [g["players"][s] for s in SIDES]
        if any("user" not in p or "aiLevel" in p or p["user"].get("title") == "BOT"
               for p in players):
            continue
        line = g["moves"].split()
        if len(line) < 60:
            continue
        assert g["id"] not in ids
        ids.add(g["id"])
        turn = hashlib.sha256(g["id"].encode()).digest()[-1] % 2
        for stage in (40, 100):
            if len(line) < stage + 2:
                continue
            n = stage + turn
            yield dict(game=len(ids), stage=stage, player=turn, status=g["status"],
                       rating=players[turn]["rating"], opponent=players[1-turn]["rating"],
                       outcome=None if "winner" not in g else SIDES.index(g["winner"]) == turn,
                       moves=" ".join(line[:n]), played=line[n])


def main(file, replay):
    assert hashlib.sha256(file.read_bytes()).hexdigest() == "58bbec58dd05005f697999a1555039c76399944ea14dea0030c4d37040834b5f"
    rows = list(cases(file))
    assert Counter(r["stage"] for r in rows) == {40: 6495, 100: 4778}
    src = "".join(r["moves"] + " " + r["played"] + "\n" for r in rows)
    chk = subprocess.run([replay], input=src, capture_output=True, check=True, text=True)
    if chk.stderr:
        raise RuntimeError(chk.stderr)
    for r, output in zip(rows, chk.stdout.splitlines(), strict=True):
        if output.startswith("error "):
            raise ValueError((r["game"], output))
        tag, move, board, color = output.split()
        assert tag == "ok" and color == "bw"[r["player"]]
        print(json.dumps(dict(r, move=move, board=board), separators=(",", ":")))


if __name__ == "__main__":
    main(*map(Path, sys.argv[1:]))
