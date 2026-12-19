"""Locate null categories without parsing the full moves of completed scored pairs."""
import json
from pathlib import Path
import re
import sys

def read(p):
    return json.loads(p.read_bytes())

def report(sets):
    for name, lo, hi in sets:
        root = Path('data/matches') / name
        m = read(root / 'manifest.json')
        assert m['canonical_rules'] == ['L1','L2','P0','P3','R1','E1','E3']
        assert m['max_ply'] == 4096 and lo > 0 and hi >= lo
        skipped = []
        for n in range(lo,hi+1):
            p = root / 'pairs' / f'{n:020}.json'
            with p.open("rb") as f:
                f.seek(-64,2)
                z = re.search(rb'"category": (null|[0-4])\s*\}\s*$',f.read())
                assert z, p
            if z[1] == b"null":
                r = read(p)
                assert r["pair_number"] == n and r["category"] is None
                capped = [i+1 for i,g in enumerate(r["games"]) if g["termination"]["kind"]=="cutoff"]
                assert capped and len(r["games"])==2
                skipped.append([n,capped])
        print(json.dumps(dict(name=name,first=lo,last=hi,skipped=skipped)),flush=True)

def saved(path):
    seen = set()
    for line in path.read_text().splitlines():
        name, a, b = line.split()
        for index in range(int(a), int(b)+1):
            assert (name,index) not in seen
            seen.add((name,index))
        yield name, int(a), int(b)


if __name__ == "__main__":
    report(saved(Path(sys.argv[1])))
