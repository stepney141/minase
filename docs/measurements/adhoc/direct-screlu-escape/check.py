"""Verify exchanges against all three recorded moves independently of the rules library."""

import json
import runpy
import sys
from collections import Counter
from pathlib import Path

NAMES = dict(
    zip(
        "pilamvbrhdqkeftcsgoxn",
        "Pawn GoBetween Lance ReverseChariot SideMover VerticalMover Bishop Rook DragonHorse DragonKing FreeKing King DrunkElephant FerociousLeopard BlindTiger CopperGeneral SilverGeneral GoldGeneral Kirin Phoenix Lion".split(),
        strict=True,
    )
)
PLUS = dict(
    zip(
        "pilamvbrhdeftcsgox",
        "GoldGeneral DrunkElephant WhiteHorse Whale FreeBoar FlyingOx DragonHorse DragonKing HornedFalcon SoaringEagle CrownPrince Bishop FlyingStag SideMover VerticalMover Rook Lion FreeKing".split(),
        strict=True,
    )
)


def check(api, old, entry):
    path = Path("data/matches", entry["name"], "pairs", f"{entry['pair']:020}.json")
    saved = json.loads(path.read_bytes())
    game = saved["games"][entry["game"] - 1]
    prefix = saved["opening"]["moves"]
    ply = entry["ply"]
    commands = prefix + [t["response"]["usi"] for t in game["turns"]]
    assert commands[ply - 2 : ply + 1] == entry["line"]
    assert (ply - 1 <= len(prefix)) == entry["preset"]
    assert (game["candidate_color"] != entry["own"]) == entry["side"]

    def value(p):
        k, _, promoted, _ = p
        if old["is_royal"](k.upper(), promoted):
            return 2600
        return old["value"](k.upper(), promoted)

    board = {
        pos: (k, side, promoted, pos)
        for pos, (k, side, promoted) in api["parse_board"](api["START"]).items()
    }
    totals = []
    for i, move in enumerate(commands[: ply + 1], 1):
        src, *path = [(int(f), api["RANKS"].index(r)) for f, r in api["SQ"].findall(move)]
        man = board.pop(src)
        k, side, promoted, sq = man
        assert (i - 1) % 2 == side
        victims = [board.pop(p) for p in path if p in board]
        assert all(v[1] != side for v in victims)
        assert not (promoted and move.endswith("+"))
        end = (k, side, promoted or move.endswith("+"), sq)
        board[path[-1]] = end
        if i < ply - 1:
            continue
        totals.append(sum(map(value, victims)) + value(end) - value(man))
        if i == ply - 1:
            assert len(victims) == entry["prior"]
        if i == ply:
            rank = {"b": 1, "r": 2}[entry["kind"]]
            tag = (entry["file"], 11 - rank if entry["own"] == "black" else rank)
            (target,) = [v for v in victims if v[-1] == tag]
            assert target[0] == entry["kind"] and len(victims) == 1 + entry["companions"]
            assert (PLUS if promoted else NAMES)[k] == entry["actor"] and entry[
                "promoted"
            ] == promoted
            assert (PLUS if end[2] else NAMES)[k] == entry["after"]
            assert value(man) - value(target) == entry["actor_margin"]
            attacker = sq
        if i == ply + 1:
            assert len(victims) == entry["obtained"]
            assert any(v[-1] == attacker for v in victims) == entry["recaptured"]
    if len(totals) == 2:
        assert not entry["recaptured"] and not entry["obtained"]
        totals.append(0)
    assert totals == [entry[k] for k in ("prior_gain", "loss", "reply_gain")]


def count(row):
    margin = row["actor_margin"]
    clean = row["recaptured"] and not row["companions"] and row["obtained"] == 1
    loss = row["loss"] - row["reply_gain"]
    net = loss - row["prior_gain"]
    vertical = row["actor"] == "VerticalMover"
    retreat = row["escape"] is not None
    return dict(
        n=1,
        quiet=row["quiet"],
        open=row["open"],
        escape=retreat,
        other=bool(row["other"]),
        neither=not row["other"] and not retreat,
        can=row["can"],
        took=row["recaptured"],
        less=row["recaptured"] and margin < 0,
        equal=row["recaptured"] and margin == 0,
        more=row["recaptured"] and margin > 0,
        two_loss=loss > 0,
        three_loss=net > 0,
        vertical_loss=net > 0 and vertical,
        vertical_loss_escape=net > 0 and vertical and retreat,
        vertical_escape=vertical and retreat,
        three_lost_escape=net > 0 and retreat,
        three_lost_other=net > 0 and bool(row["other"]),
        three_lost_neither=net > 0 and not row["other"] and not retreat,
        three_lost_quiet=net > 0 and row["quiet"],
        took_vertical=vertical and row["recaptured"],
        single=clean,
        vertical_clean=clean and vertical,
        unanswered=not row["prior"] and not row["obtained"],
        uncovered=not row["can"],
        double=row["companions"] > 0,
        nomove=len(row["line"]) == 2,
    )


def main(folder, module, legacy):
    api = runpy.run_path(str(module))
    old = runpy.run_path(str(legacy))
    rows = [json.loads(s) for s in (folder / "cases.jsonl").read_bytes().splitlines()]
    assert len(rows) == 1410
    for r in rows:
        check(api, old, r)
    names = list(dict.fromkeys(r["name"] for r in rows))
    public = [n for n in names if n.startswith("direct-screlu-combined-vs-v350")]
    assert len(public) == 4
    for name, items in [(n, [n]) for n in names] + [("combined", public)]:
        for role in [0, 1]:
            for k in "rb":
                group = [
                    r for r in rows if r["side"] == role and r["name"] in items and r["kind"] == k
                ]
                free = [r for r in group if not r["preset"]]
                tab = Counter()
                for r in free:
                    tab.update(count(r))
                actors = Counter(r["actor"] for r in free if r["recaptured"])
                games = Counter((r["name"], r["pair"], r["game"]) for r in free)
                assert (
                    sum(actors.values()) == tab["took"] == tab["less"] + tab["equal"] + tab["more"]
                )
                print(json.dumps([name, role, k, len(group), len(games), tab, actors]))


if __name__ == "__main__":
    main(*map(Path, sys.argv[1:]))
