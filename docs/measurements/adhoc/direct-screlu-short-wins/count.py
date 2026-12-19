"""Count positions, games and continuations in non-winning play, including final replies."""
from collections import Counter, defaultdict
import json
from pathlib import Path
import sys


def main(records, pilot, *specs):
    counts = defaultdict(Counter)
    by_reason = defaultdict(Counter)
    examples = []
    last24 = {}
    with pilot.open() as f:
        for line in f:
            row = json.loads(line)
            key = row["run"], row["pair"], row["game"]
            assert key not in last24
            last24[key] = row["examined"]

    with records.open() as f:
        for spec in specs:
            name, n = spec.split("=")
            folder = Path("data/matches") / name
            c = counts[name]
            for k in range(1, int(n) + 1):
                pair = json.loads((folder / f"pairs/{k:020}.json").read_text())
                assert k == pair["pair_number"]
                if pair["category"] is None:
                    assert any(g["termination"]["kind"] == "cutoff" for g in pair["games"])
                    c["discarded_pairs"] += 1
                    continue
                for j, g in enumerate(pair["games"], 1):
                    x = json.loads(next(f))
                    key = name, k, j
                    assert key == (x["run"], x["pair"], x["game"])
                    assert g["candidate_color"] == x["candidate"]
                    assert g["termination"] == x["result"]
                    winner = x["result"].get("winner")
                    end = x["result"]["reason"]
                    hands = g["turns"]
                    assert x["moves"] == len(hands)
                    c["games"] += 1
                    c["draws"] += winner is None
                    c["branches"] += x["branches"]
                    selected = [i+1 for i, t in enumerate(hands) if t["side"] != winner]
                    rows = {r["hand"]: r for r in x["examined"]}
                    assert len(rows) == len(x["examined"])
                    assert list(rows) == selected
                    if key in last24:
                        late = [r for i, r in rows.items() if i > len(hands) - 24]
                        assert late == last24.pop(key)
                    if not rows:
                        assert winner and len(hands) == 1
                        c["loss_no_turn"] += 1
                        by_reason[end]["without_turn"] += 1
                    c["turns"] += len(rows)
                    c["root_moves"] += sum(t["legal"] for t in rows.values())
                    flags = set()
                    for i, r in rows.items():
                        h = hands[i-1]
                        assert r["side"] == h["side"]
                        assert r["final"] == (i in (len(hands), len(hands) - 1))
                        kind = ("candidate" if x["candidate"] == r["side"] else "baseline")
                        observed = h["response"]["usi"]
                        if r["chosen_forces_win"]:
                            # After the opponent's recorded reply an immediate win must still exist.
                            assert rows[i+2]["win"]
                            c["forced_but_continued"] += 1
                        can_win = r["win"] is not None or r["three"] is not None
                        missed = can_win and not r["chosen_forces_win"]
                        draw = bool(winner and r["draw"])
                        options = {"one": bool(r["win"]), "three": bool(r["three"]),
                                   "missed": missed, "draw_in_loss": draw}
                        for flag, take in options.items():
                            if take:
                                flags.add(flag)
                                c[flag] += 1
                                c[kind + "_" + flag] += 1
                        escape = False
                        if r["final"] and winner is not None:
                            assert r["chosen_loses_by_reply"]
                            p = by_reason[end]
                            p["losses"] += 1
                            escape = r["escape"] is not None
                            p["escapes"] += escape
                            p["escape_or_better"] += bool(escape or can_win or draw)
                            c["final_escapes"] += escape
                            if escape:
                                assert r["escape"] != observed
                                c[kind + "_final_escapes"] += 1
                                p[h["evaluation"]["score"]["kind"] if h["evaluation"] else "missing"] += 1
                        if can_win or draw or escape:
                            examples.append(dict(run=name, pair=k, game=j, hand=i, actual=observed,
                                                 engine=kind, evaluation=h["evaluation"], cause=end,
                                                 win=r["win"], three=r["three"], draw=r["draw"],
                                                 forces=r["chosen_forces_win"], escape=r["escape"]))
                    for flag in flags:
                        c[flag + "_games"] += 1
    assert not last24
    with records.open() as f:
        assert sum(1 for _ in f) == sum(r["games"] for r in counts.values())
    print(json.dumps(dict(per_run=counts, overall=sum(counts.values(), Counter()),
                          ending=by_reason, examples=examples), indent=2))


if __name__ == "__main__":
    main(Path(sys.argv[1]), Path(sys.argv[2]), *sys.argv[3:])
