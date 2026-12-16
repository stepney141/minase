"""Compare the mate decision, the reported line and the shortest mate on the same histories."""
import json
from pathlib import Path
import runpy
import subprocess
import sys


def histories(file, rules):
    seen = set()
    for row in file.read_text().splitlines():
        run, n, j, h = row.split("\t")
        n, j, h = map(int, (n, j, h))
        key = run, n, j, h
        assert key not in seen
        seen.add(key)
        root = Path("data/matches", run)
        meta = json.loads((root / "manifest.json").read_bytes())
        assert meta["rules_source"] in ("lishogi", "JCSA")
        if meta["rules_source"] != rules:
            continue
        record = json.loads((root / "pairs" / f"{n:020d}.json").read_bytes())
        assert record["pair_number"] == n and record["category"] is not None
        assert 1 <= j <= 2 and h >= 1
        game = record["games"][j-1]
        turns = game["turns"]
        actor = turns[h-1]["side"]
        assert actor != game["termination"].get("winner")
        history = record["opening"]["moves"] + [t["response"]["usi"] for t in turns[:h-1]]
        assert actor == ("black" if len(history) % 2 == 0 else "white")
        yield key, actor, history, turns[h-1]["response"]["usi"]


def verify(p, api, solve, history, actor, goal, limit):
    result = solve(p, api, history, goal, limit)
    assert result["visits"] <= limit
    if result["status"] == "mate":
        line = result["line"]
        api["send"](p, "position startpos moves " + " ".join(history + line), "state")
        final, = api["read"](p, "state ")
        assert " status win " + actor + " " in final
        if goal == "shortest":
            fields = dict(s.split("=") for s in result["shortest"].split()[3:])
            assert fields["status"] in ("exact", "upper_bound")
            assert fields["line"] in ("restored", "upper_bound")
            if fields["status"] == "exact" and fields["line"] == "upper_bound":
                assert int(fields["plies"]) <= len(line)
            else:
                assert int(fields["plies"]) == len(line)
    return result


def main(base, jcsa, cases, engine, net, mb, limit):
    for rules, folder, module in (
        ("lishogi", base / "direct-screlu-checking-wins", base / "direct-screlu-resignation"),
        ("JCSA", jcsa, jcsa),
    ):
        api = runpy.run_path(str(module / "replay.py"))
        solve = runpy.run_path(str(folder / "verify.py"))["solve"]
        with subprocess.Popen([engine, "--protocol", "usi"], text=True,
                              stdin=subprocess.PIPE, stdout=subprocess.PIPE) as p:
            try:
                api["setup"](p, net, 99999, mb)
                for key, actor, history, actual in histories(cases, rules):
                    answers = {goal: verify(p, api, solve, history, actor, goal, limit)
                               for goal in ("any", "shortest")}
                    print(json.dumps(dict(key=key, actor=actor, actual=actual, rules=rules,
                                          mib=mb, visits=limit, **answers)), flush=True)
            finally:
                if p.poll() is None:
                    api["send"](p, "quit")
                if p.wait(timeout=20):
                    raise RuntimeError(p.returncode)


if __name__ == "__main__":
    main(*map(Path, sys.argv[1:6]), *map(int, sys.argv[6:]))
