"""Try playing the observed move 4c4d at earlier White turns in one illustrative game."""

import json
import runpy
import subprocess
import sys
from contextlib import ExitStack
from pathlib import Path


def game(spec):
    root = Path("data/matches", spec["match"])
    manifest = json.loads((root / "manifest.json").read_bytes())
    assert spec["rules"] == ",".join(manifest["canonical_rules"])
    pair = json.loads((root / "pairs" / f"{spec['pair']:020}.json").read_bytes())
    record = pair["games"][spec["game"] - 1]
    assert record["candidate_color"] == "white" and pair["pair_number"] == 5
    assert record["termination"] == dict(
        kind="adjudicated_win", reason="RoyalCapture", winner="black"
    )
    moves = pair["opening"]["moves"] + [s["response"]["usi"] for s in record["turns"]]
    assert len(moves) == 589 and moves[131] == spec["target"]
    assert all(not m.startswith(("3b", "3c", "4c")) for m in moves[1:131:2])
    return moves


def score(p, api, history, spec, nodes):
    api["send"](p, "usinewgame")
    data = api["query"](p, history, "nodes " + str(nodes))
    assert data["state"].startswith("state rules " + spec["rules"] + " board ")
    depth, unit, v, count, pv = data["depths"][-1]
    assert 0 < count <= nodes and depth == len(data["depths"]) and data["best"] == pv.split()[0]
    return dict(unit=unit, score=int(v), nodes=count, depth=depth, pv=pv.split())


def probe(dest, api, engine, cfg, moves, spec):
    with engine(api, cfg, False) as p, (dest / "roots.jsonl").open("x") as out:
        for hand in range(22, 132, 2):
            past = moves[: hand - 1]
            actual = moves[hand - 1]
            target = spec["target"]
            api["send"](p, "position startpos moves " + " ".join(past), "state", "moves")
            state, line = api["read"](p, "moves ")
            assert state.endswith(" w status ongoing")
            choices = line.split()[1:]
            assert actual in choices and actual != target
            record = dict(hand=hand, actual=actual, legal=target in choices)
            record["alternatives"] = [m for m in choices if m.startswith("4c")]
            if record["legal"]:
                record["parent"] = score(p, api, past, spec, 320000)
                for limit in [320000, 2000000] if hand in spec["sample"] else [320000]:
                    pair = [
                        score(p, api, past + [choice], spec, limit) for choice in (actual, target)
                    ]
                    item = {"played": pair[0], "earlier": pair[1]}
                    if all(z["unit"] == "cp" for z in pair):
                        item["difference"] = pair[0]["score"] - pair[1]["score"]
                    record[str(limit)] = item
            print(json.dumps(record, separators=(",", ":")), file=out, flush=True)


def play_games(dest, api, engine, cfg, moves, spec, play, nodes):
    assert nodes in spec["nodes"]
    roots = [json.loads(x) for x in (dest / "roots.jsonl").open()]
    assert [s["hand"] for s in roots] == list(range(22, 132, 2))
    for i, hand in enumerate(spec["sample"]):
        root = roots[(hand - 22) // 2]
        assert root["hand"] == hand and root["actual"] == moves[hand - 1]
        if not root["legal"]:
            continue
        for label in ("recorded", "earlier") if i % 2 == 0 else ("earlier", "recorded"):
            first = moves[hand - 1] if label == "recorded" else spec["target"]
            path = dest / f"{hand}-{label}-{nodes}.json"
            with ExitStack() as st:
                players = [st.enter_context(engine(api, cfg, False)) for _ in range(2)]
                game = play(api, players, moves[: hand - 1], [first], nodes, spec["rules"])
            with path.open("x") as out:
                json.dump(dict(hand=hand, label=label, nodes=nodes, **game), out)
            print(path.name, flush=True)


def piece_history(api, start, moves):
    origins = {s: s for s in start}
    promoted = set()
    events = []
    watched = {(3, 1), (3, 2), (4, 2)}
    for hand, move in enumerate(moves, 1):
        path = [(int(f), api["RANKS"].index(r)) for f, r in api["SQ"].findall(move)]
        tag = origins.pop(path[0])
        assert start[tag][1] == (hand - 1) % 2

        def piece(t):
            return ("+" if t in promoted else "") + start[t][0]

        captured = []
        for dest in path[1:]:
            other = origins.pop(dest, None)
            if other is not None:
                assert start[tag][1] != start[other][1]
                captured.append(other)
        if tag in watched or watched.intersection(captured) or hand in (556, 558):
            events.append([hand, move, piece(tag), [piece(t) for t in captured]])
        if move.endswith("+"):
            assert tag not in promoted
            promoted.add(tag)
        origins[path[-1]] = tag
    return events


def verify(dest, source, moves, spec, notation, mob):
    roots = [json.loads(x) for x in (dest / "roots.jsonl").open()]
    assert [s["hand"] for s in roots] == list(range(22, 132, 2))
    legal = [s for s in roots if s["legal"]]
    events = runpy.run_path(str(mob / "events.py"))["events"]
    initial = notation["parse_board"](notation["START"])
    games = [dict(moves=moves, status="win black royalcapture", rules=spec["rules"])]
    reports = []
    for s in legal:
        hand = s["hand"]
        if hand not in spec["sample"]:
            continue
        for cap in spec["nodes"]:
            for label in ("recorded", "earlier"):
                file = dest / f"{hand}-{label}-{cap}.json"
                data = json.loads(file.read_bytes())
                assert [data[k] for k in ("hand", "label", "nodes")] == [hand, label, cap]
                first = data["moves"][0]
                assert first == (moves[hand - 1] if label == "recorded" else spec["target"])
                history = moves[: hand - 1] + data["moves"]
                games.append(dict(moves=history, status=data["status"], rules=spec["rules"]))
                facts = events(notation, initial, history)
                reports.append(
                    dict(
                        hand=hand,
                        nodes=cap,
                        label=label,
                        status=data["status"],
                        plies=len(history),
                        first=data["moves"][:8],
                        rook=facts[3, 2],
                        bishop=facts[3, 1],
                        horse=facts[4, 2],
                        depth_zero="depth_zero" in data,
                    )
                )
    raw = "".join(json.dumps(s) + "\n" for s in games)
    checked = subprocess.check_output([source / "target/release/referee"], text=True, input=raw)
    assert list(map(int, checked.split())) == [len(games), sum(len(s["moves"]) for s in games)]
    print(
        json.dumps(
            dict(n=len(legal), games=reports, actual=piece_history(notation, initial, moves))
        )
    )


def main(action, dest, source, module, notation, mob):
    spec = json.loads(Path(__file__).with_name("design.json").read_bytes())
    api = runpy.run_path(str(module))
    root = runpy.run_path(str(source / "roots.py"))
    cfg = root["config"](source)
    assert cfg[0]["source"][0] == spec["match"] and cfg[0]["hash_mb"] == 32
    moves = game(spec)
    if action == "probe":
        probe(dest, api, root["player"], cfg, moves, spec)
    elif action == "report":
        verify(dest, source, moves, spec, runpy.run_path(str(notation)), mob)
    else:
        play = runpy.run_path(str(source / "continue.py"))["play"]
        play_games(dest, api, root["player"], cfg, moves, spec, play, int(action))


if __name__ == "__main__":
    main(sys.argv[1], *map(Path, sys.argv[2:]))
