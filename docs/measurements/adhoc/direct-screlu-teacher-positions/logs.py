"""Verify that all teacher shards used the same generation policy."""

import json
import sys
from collections import Counter
from hashlib import sha256
from pathlib import Path


def collect(folder, gen):
    spec = json.loads((folder / str(gen) / "schedule.json").read_bytes())
    totals = Counter()
    concurrency = Counter()
    per_shard = []
    seeds = []
    for i, item in enumerate(spec["files"]):
        path = Path(item["path"])
        assert path == Path(f"data/nnue-generation-iteration/gen-{gen}/teacher/book-{i}.mnsd")
        raw = (path.parents[1] / "logs" / path.with_suffix(".log").name).read_bytes()
        _, summary = raw.decode().split("\nsummary:\n")
        lines = summary.strip().splitlines()
        fields = dict(line.split(": ", 1) for line in lines)
        assert len(fields) == len(lines)
        assert fields["commit"] == "f2eb705febe317229addc561ff8a0838c545e2eb"
        assert fields["rules"] == "L1,L2,P0,P3,R1,E1,E3"
        for k, n in dict(
            games=7500,
            games_completed=7500,
            nodes=20000,
            hash_mb=16,
            max_ply=4000,
            random_moves_max=0,
            injections_performed=0,
        ).items():
            assert int(fields[k]) == n
        concurrency[int(fields["concurrency"])] += 1
        seeds.append(int(fields["seed"]))
        counts = {
            k: int(fields[k])
            for k in (
                "games",
                "games_discarded_max_ply",
                "win_reason_evaluation_adjudication",
                "excluded_mate_band",
                "excluded_check",
                "excluded_tactical",
                "searched_positions",
                "recorded_positions",
                "rejected_openings",
                "black_wins",
                "white_wins",
                "draws",
            )
        }
        assert (
            sum(counts[k] for k in ("games_discarded_max_ply", "black_wins", "white_wins", "draws"))
            == counts["games"]
        )
        assert counts["win_reason_evaluation_adjudication"] > 0
        totals.update(counts)
        per_shard.append(
            dict(
                log=sha256(raw).hexdigest(),
                data=item["sha256"],
                records=counts["recorded_positions"],
            )
        )
    assert len(set(seeds)) == len(per_shard) == 43 * gen
    return dict(files=per_shard, totals=totals, parallel=concurrency, seeds=seeds)


if __name__ == "__main__":
    rows = {k: collect(Path(sys.argv[1]), k) for k in (1, 3)}
    assert set(rows[1]["seeds"]).isdisjoint(rows[3]["seeds"])
    print(json.dumps(rows))
