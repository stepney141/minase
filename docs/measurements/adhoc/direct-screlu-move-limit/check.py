"""Check actual and one winning continuation per turn on a capped game, then probe cold."""
import hashlib
import json
from pathlib import Path
import runpy
import sys


def probe(proc, api, prefix, actor, row, played, caps):
    def status(moves):
        print("usinewgame", file=proc.stdin)
        print("position startpos moves", " ".join(moves), file=proc.stdin)
        print("state", file=proc.stdin, flush=True)
        s, = api["read_until"](proc, "state ")
        assert s.startswith("state rules L1,L2,P0,P3,R1,E1,E3 board ")
        return s.split(" status ")[1]

    win, reason = row["win"]
    assert reason == "BareKing" and win != played
    assert status(prefix + [win]) == "win " + actor + " bare-king"
    assert status(prefix + [played]) == "ongoing"
    for cap in caps:
        assert status(prefix) == "ongoing"
        print("go nodes", cap, file=proc.stdin, flush=True)
        lines = api["read_until"](proc, "bestmove ")
        info = [x.split() for x in lines if x.startswith("info depth ")][-1]
        move = api["only"](lines, "bestmove ").split()[0]
        assert info[info.index("pv") + 1] == move and int(info[7]) <= cap
        final = status(prefix + [move])
        yield dict(move=move, cap=cap, depth=int(info[2]), score=info[4:6],
                   nodes=int(info[7]), status=final)


def main(driver, net, source, destinations):
    api = runpy.run_path(str(driver))
    with destinations.open("x") as out:
        for record in source.read_text().splitlines():
            r = json.loads(record)
            root = Path("data/matches", r["run"])
            manifest = json.loads((root / "manifest.json").read_bytes())
            pair = json.loads((root / "pairs" / f'{r["pair"]:020}.json').read_bytes())
            g = pair["games"][r["game"] - 1]
            assert r["result"]["kind"] == g["termination"]["kind"] == "cutoff"
            assert len(g["turns"]) == len(r["examined"]) == r["moves"]
            assert r["candidate"] == g["candidate_color"]
            opening = pair["opening"]["moves"]
            moves = [x["response"]["usi"] for x in g["turns"]]
            assert len(opening) + len(moves) == manifest["max_ply"] == 4096
            cases = [x for x in r["examined"] if x["win"]]
            print(r["pair"], r["game"], len(cases), flush=True)
            for label in ("baseline", "candidate"):
                identity = manifest[label]["identity"]
                engine = Path("target/match-cache", identity["hash"], "minase")
                assert hashlib.sha256(engine.read_bytes()).hexdigest() == identity["sha256"]
                assert Path(dict(manifest[label]["options"])["EvalFile"]).stem == net.stem
                with api["start"](engine, net) as proc:
                    for i, row in enumerate(cases):
                        j = row["hand"] - 1
                        actor = g["turns"][j]["side"]
                        assert row["side"] == actor
                        caps = (20000, 80000, 400000, 2000000) if i in (0, len(cases)-1) else ()
                        checks = list(probe(proc, api, opening + moves[:j], actor, row,
                                            moves[j], caps))
                        data = dict(run=r["run"], pair=r["pair"], game=r["game"], hand=j+1,
                                    actor=actor, candidate=r["candidate"], played=moves[j],
                                    win=row["win"], active=label, checks=checks)
                        print(json.dumps(data, separators=(",", ":")), file=out, flush=True)


if __name__ == "__main__":
    main(*map(Path, sys.argv[1:]))
