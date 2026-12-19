"""Play out the actual move and a pre-specified alternative to an avoidable short loss."""

import json
import runpy
import sys
from contextlib import ExitStack
from hashlib import sha256
from pathlib import Path


def player(entry, net):
    identity = entry["identity"]
    assert identity["args"] == []
    exe = Path("target/match-cache", identity["hash"], "minase")
    assert sha256(exe.read_bytes()).hexdigest() == identity["sha256"]
    ((option, recorded),) = entry["options"]
    assert option == "EvalFile" and Path(recorded).stem == entry["network_sha256"]
    assert sha256(net.read_bytes()).hexdigest() == entry["network_sha256"]
    return ({"net": entry["network_sha256"]}, exe, str(net))


def prepare(t, gen3):
    run = t["run"]
    root = Path("data/matches", run)
    manifest = json.loads((root / "manifest.json").read_bytes())
    pair = json.loads((root / "pairs" / f"{t['pair']:020}.json").read_bytes())
    game = pair["games"][t["game"] - 1]
    opening = pair["opening"]["moves"]
    history = opening + [row["response"]["usi"] for row in game["turns"]]
    index = t["ply"] - 1
    ref = game["turns"][index - len(opening)]
    assert index >= len(opening)
    assert ref["evaluation"]["score"] == t["score"]
    assert history[index] == t["move"] and t["move"] not in t["escape"]
    roles = ["candidate", "baseline"]
    if game["candidate_color"] == "white":
        roles.reverse()
    assert roles[index % 2] == t["role"]
    assert ref["side"] != game["termination"]["winner"]
    direct = Path(manifest["candidate"]["options"][0][1])
    engines = [player(manifest[role], gen3 if role == "baseline" else direct) for role in roles]
    case = dict(
        key=[run, t["pair"], t["game"], t["ply"]],
        side=ref["side"],
        moves=history[:index],
        options=sorted(t["escape"]),
        actual=t["move"],
        rules=",".join(manifest["canonical_rules"]),
    )
    return engines, case


def run(step, folder, chooser, tools, base, gen3):
    api = runpy.run_path(str(base / "direct-screlu-resignation/replay.py"))
    choose = runpy.run_path(str(chooser / "choose.py"))
    play = runpy.run_path(str(tools / "continue.py"))["play"]
    plan = json.loads((folder / "continuation.json").read_bytes())
    assert plan["hash"] == 32 and step in ("choose", "play")
    detected = json.loads((folder / "summary.json").read_bytes())["forced"]
    rows = [t for t in detected if t["escape"]]
    assert len({(t["run"], t["pair"], t["game"], t["ply"]) for t in rows}) == len(rows)
    dest = folder / "played"
    dest.mkdir(exist_ok=True)
    lines = []
    for i, t in enumerate(rows):
        players, r = prepare(t, gen3)
        root = players[len(r["moves"]) % 2]

        def search(mv, limit):
            return choose["score"](api, root, r, mv, limit)

        target = dest / f"{i:04d}-choices.json"
        if step == "choose" and not target.is_file():
            scores = {m: search(m, plan["pick"]) for m in r["options"]}
            pick = min(scores, key=lambda m: (choose["rank"](scores[m]), m))
            ordinary = {str(n): search(None, n) for n in plan["limits"]}
            after = {m: search(m, 320000) for m in (pick, r["actual"])}
            result = dict(
                key=r["key"],
                actual=r["actual"],
                scores=scores,
                choice=pick,
                parent=ordinary,
                escapes={n: s[4][0] in scores for n, s in ordinary.items()},
                check=after,
            )
            with target.open("x") as f:
                json.dump(result, f, separators=(",", ":"))
        selected = json.loads(target.read_bytes())
        assert selected["key"] == r["key"] and set(selected["scores"]) == set(r["options"])
        assert selected["choice"] in r["options"] and selected["actual"] == r["actual"]
        if step == "choose":
            print(
                json.dumps({k: selected[k] for k in ["key", "actual", "choice", "escapes"]}),
                flush=True,
            )
            continue
        for limit in plan["continuation"]:
            for label in ("actual", "choice"):
                mv = selected[label]
                path = dest / f"{i:04d}-{limit}-{label}.json"
                if not path.is_file():
                    with ExitStack() as stack:
                        tasks = [
                            stack.enter_context(choose["engine"](api, cfg, r["rules"]))
                            for cfg in players
                        ]
                        trace = play(api, tasks, r["moves"], [mv], limit, r["rules"])
                    with path.open("x") as f:
                        json.dump(
                            dict(key=r["key"], limit=limit, label=label, **trace),
                            f,
                            separators=(",", ":"),
                        )
                item = json.loads(path.read_bytes())
                assert item["moves"][0] == mv and item["key"] == r["key"]
                assert item["limit"] == limit and item["label"] == label
                print(i, label, limit, len(item["moves"]), item["status"], flush=True)
                lines.append(
                    json.dumps(
                        dict(
                            moves=r["moves"] + item["moves"],
                            rules=r["rules"],
                            status=item["status"],
                        )
                    )
                )
    if step == "play":
        assert len(lines) == 2 * len(rows) * len(plan["continuation"])
        verify = runpy.run_path(str(chooser / "paired.py"))["verify"]
        verify(lines, tools / "target/release/referee")


if __name__ == "__main__":
    run(sys.argv[1], *map(Path, sys.argv[2:]))
