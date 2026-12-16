"""Group the same material exchanges by the initial types of actors and victims."""

import json
import runpy
import sys
from collections import Counter, defaultdict
from pathlib import Path

# A promoted kirin remains in group O. A lion in the initial position is in N.
KINDS = "RBOHDQN"
GROUPS = (*KINDS, "rest")


def group(k):
    return k if k in KINDS else "rest"


def ledgers():
    return {k: [0, 0, 0] for k in GROUPS}


def track(api, price, start, moves, opening):
    # Each piece keeps the kind and owner it had in the initial position.
    # This also keeps an unambiguous identity after a lion returns to its source.
    board = {
        loc: (kind.upper(), owner, raised, loc) for loc, (kind, owner, raised) in start.items()
    }
    total = [sum(price(k, p) for k, c, p, _ in board.values() if c == side) for side in (0, 1)]
    assert total[0] == total[1]
    accounts = [ledgers(), ledgers()]
    events = [defaultdict(set), defaultdict(set)]
    targets = [Counter(), Counter()]
    original = Counter()
    for k, side, p in start.values():
        if side == 0:
            original[group(k.upper())] += price(k.upper(), p)
    snapshots = {}
    first = {}

    def save():
        live = [Counter(), Counter()]
        for k, c, p, _ in board.values():
            live[c][group(k)] += price(k, p)
        assert [sum(side.values()) for side in live] == total
        for side in (0, 1):
            for k, (credit, promotion, loss) in accounts[side].items():
                assert loss >= 0 and credit >= 0
                before = original[k]
                assert before + promotion - loss == live[side][k]
            assert sum(r[2] for r in accounts[side].values()) == sum(
                r[0] for r in accounts[1 - side].values()
            )
        earned = [sum(take + prom for take, prom, _ in side.values()) for side in accounts]
        assert total[0] - total[1] == earned[0] - earned[1]
        return [
            {
                "ledger": {k: v.copy() for k, v in accounts[s].items()},
                "counts": {k: len(v) for k, v in events[s].items()},
                "targets": dict(targets[s]),
            }
            for s in (0, 1)
        ]

    for i, move in enumerate(moves):
        side = i % 2
        if i == opening:
            base = total[0] - total[1]
        if i >= opening:
            diff = (total[0] - total[1] - base) * (1 - 2 * side)
            for limit in (1500, 3000, 5000):
                if diff >= limit:
                    first.setdefault((side, limit), (i, diff, total[1 - side]))
        src, *route = [(int(f), api["RANKS"].index(r)) for f, r in api["SQ"].findall(move)]
        k, c, p, origin = board.pop(src)
        assert side == c and 1 <= len(route) <= 2
        g = group(k)
        for dest in route:
            if dest not in board:
                continue
            victim, owner, raised, tag = board.pop(dest)
            assert owner == 1 - side
            value = price(victim, raised)
            total[owner] -= value
            accounts[side][g][0] += value
            accounts[owner][group(victim)][2] += value
            events[side][g + ".took"].add(origin)
            events[owner][group(victim) + ".lost"].add(tag)
            targets[side][g + "." + ("+" if raised else "") + victim] += 1
        if move.endswith("+"):
            assert not p
            gain = price(k, True) - price(k, False)
            total[side] += gain
            accounts[side][g][1] += gain
            events[side][g + ".promoted"].add(origin)
            p = True
        board[route[-1]] = k, c, p, origin
        if i + 1 in (100, 160):
            snapshots[str(i + 1)] = save()
    end = save()
    for h in ("100", "160"):
        if len(moves) < int(h):
            snapshots[h] = end
    snapshots["end"] = end
    return snapshots, first


def lead_reference(folder, name):
    data = {}
    with (folder / (name + ".checked.jsonl")).open() as f:
        for line in f:
            r = json.loads(line)
            n, i, j, role, limit = r["key"]
            side = r["side"]
            assert n == name and role == int((side == 0) != (j == 1))
            key = i, j, side, limit
            assert key not in data
            data[key] = (len(r["moves"]), r["lead"], r["enemy"])
    return data


def calculate(folder, name, api, legacy, stats, source, verify):
    match = Path("data/matches", name)
    boards = api["parse_board"](api["START"])
    games = []
    found = {}
    for pair in range(1, 201):
        raw = json.loads((match / "pairs" / f"{pair:020}.json").read_bytes())
        assert raw["pair_number"] == pair
        prefix = raw["opening"]["moves"]
        rows = []
        for j, record in enumerate(raw["games"], 1):
            assert record["candidate_color"] == ("black", "white")[j - 1]
            moves = prefix + [x["response"]["usi"] for x in record["turns"]]
            snap, leads = track(api, legacy["value"], boards, moves, len(prefix))
            if raw["category"] is not None:
                for key, val in leads.items():
                    found[(pair, j, *key)] = val
            rows.append({h: values[:: 1 if j == 1 else -1] for h, values in snap.items()})
        assert len(rows) == 2
        games.append(rows)
    if verify:
        ref = lead_reference(source, name)
        assert found == ref
    reference = json.loads((stats / (name + ".events.json")).read_bytes())
    for side, series in enumerate(reference):
        for h in ("100", "160"):
            counts = Counter()
            for pair in games:
                for g in pair:
                    counts.update(g[h][side]["counts"])
            for k in "RBOHDQ":
                for key in ("took", "lost", "promoted"):
                    assert counts[k + "." + key] == series[h][k.lower()][key]
    output = folder / (name + ".json")
    with output.open("x") as out:
        json.dump(games, out, separators=(",", ":"))
    print(name, len(games), len(found) if verify else "-", flush=True)


def run(folder, notation, legacy_path, events, leads, names):
    policy = json.loads((Path(__file__).parent / "plan.json").read_bytes())
    api = runpy.run_path(str(notation))
    legacy = runpy.run_path(str(legacy_path))
    for name in names:
        assert name in policy["runs"]
        calculate(folder, name, api, legacy, events, leads, name in policy["runs"][:4])


if __name__ == "__main__":
    run(*map(Path, sys.argv[1:6]), sys.argv[6:])
