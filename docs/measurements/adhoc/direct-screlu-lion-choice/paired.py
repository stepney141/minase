"""Pair choices, replay two continuations in a fixed order, and verify their outcomes."""

import hashlib
import json
import runpy
import subprocess
import sys
from contextlib import ExitStack
from pathlib import Path

import numpy as np

RULES = "L1,L2,P0,P3,R1,E1,E3"
WEIGHTS = ("excluded", "included")


def paired(changes):
    values, counts = np.unique(np.asarray(changes, dtype=float), return_counts=True)
    n = len(changes)
    w = np.random.default_rng(1).multinomial(n, counts / n, 10000)
    return [float(np.mean(changes)), *np.quantile(w @ values / n, [0.025, 0.975]).tolist()]


def matched(d):
    with (
        (d / "sample.jsonl").open() as cases,
        (d / "included.jsonl").open() as full,
        (d / "excluded.jsonl").open() as part,
    ):
        for line, a, b in zip(cases, full, part, strict=True):
            case = json.loads(line)
            for k, v in zip(WEIGHTS, [b, a], strict=True):
                result = json.loads(v)
                assert all(case[key] == result[key] for key in ("game", "stage", "index"))
                assert result["best"] in case["legal"] and result["nodes"] <= 20000
                case["chosen"][k] = result["best"]
            yield case


def flags(r):
    return {k: int(v in r["targets"]) for k, v in r["chosen"].items()}


def stats(rows):
    assert len(set(r["game"] for r in rows)) == len(rows)
    p = [flags(r) for r in rows]
    totals = {k: sum(v[k] for v in p) for k in p[0]}
    alone = {
        k: sum(
            int(r["chosen"][k] in r["targets"] and set(r["targets"][r["chosen"][k]]) <= {"P", "I"})
            for r in rows
        )
        for k in p[0]
    }
    changes = {}
    for a, b in [
        WEIGHTS,
        ("rest", "all"),
        ("none", "two"),
        ("gen3", "all"),
        ("trial", "all"),
        ("gen38", "all8"),
        ("trial8", "all8"),
    ]:
        changes[a + "-" + b] = dict(
            diff=paired([x[a] - x[b] for x in p]), both=sum(x[a] * x[b] for x in p)
        )
    agreement = sum(r["chosen"]["included"] == r["chosen"]["trial"] for r in rows)
    return dict(n=len(rows), totals=totals, alone=alone, changes=changes, identical=agreement)


def engine_stats(rows):
    assert len({r["game"] for r in rows}) == len(rows)
    by_pair = {}
    counts = np.zeros(2, dtype=int)
    both = 0
    for row in rows:
        v = flags(row)
        a, b = [v[k] for k in WEIGHTS]
        counts += [a, b]
        both += a * b
        key = (row["game"] - 1) // 4
        sums = by_pair.setdefault(key, [0, 0])
        sums[0] += a - b
        sums[1] += 1
    a = np.asarray(list(by_pair.values()))
    n = len(a)
    samples = np.random.default_rng(1).multinomial(n, [1 / n] * n, 10000)
    numerator, denominator = (samples @ a).T
    return dict(
        n=len(rows),
        pairs=n,
        totals=counts.tolist(),
        both=both,
        diff=[
            float(a[:, 0].sum() / len(rows)),
            *np.percentile(numerator / denominator, [2.5, 97.5]).tolist(),
        ],
    )


def rank(r):
    return hashlib.sha256(f"{r['game']}:{r['stage']}".encode("ascii")).digest()


def select(rows):
    unique = {}
    for r in sorted(rows, key=rank):
        assert "source" in r["row"] and "human" not in r["chosen"]
        v = flags(r)
        if v["excluded"] != v["included"]:
            unique.setdefault((r["game"] - 1) // 4, r)
    return list(unique.values())[:128]


def summarize(d, rows):
    records = select(rows)
    humans = list(matched(d))
    series = {
        f"{s}-{role}": engine_stats(
            [r for r in rows if r["stage"] == s and r["row"]["role"] == role]
        )
        for s in (40, 100)
        for role in (0, 1)
    }
    out = dict(
        engine=series,
        stages={s: stats([r for r in humans if r["stage"] == s]) for s in (40, 100)},
        n=len(records),
        keys=[[r["game"], r["stage"]] for r in records],
    )
    with (d / "choices.json").open("x") as f:
        json.dump(out, f, allow_nan=False)
    print(out["n"])


def play(d, tools, replay, records):
    cfg = json.loads((Path(__file__).with_name("design.json")).read_bytes())
    exe = Path("target/match-cache", cfg["engine"], "minase")
    net = Path("data/direct-screlu-evaluation", cfg["included"] + ".bin")
    assert hashlib.sha256(exe.read_bytes()).hexdigest() == cfg["sha256"]
    assert hashlib.sha256(net.read_bytes()).hexdigest() == cfg["included"]
    player_config = (dict(hash_mb=32), exe, net)
    selection = json.loads(Path(__file__).with_name("separation.json").read_bytes())
    sources = {row[0] for row in selection["source"]}
    api = runpy.run_path(str(replay))
    engine = runpy.run_path(str(tools / "roots.py"))["player"]
    follow = runpy.run_path(str(tools / "continue.py"))["play"]
    (d / "played").mkdir(exist_ok=True)
    for i, r in enumerate(records):
        key = [r["game"], r["stage"]]
        source, pair, g = r["row"]["source"]
        assert source in sources
        raw = json.loads(Path("data/matches", source, "pairs", f"{pair:020}.json").read_bytes())
        hist = raw["opening"]["moves"] + [
            turn["response"]["usi"] for turn in raw["games"][g - 1]["turns"]
        ]
        prefix = r["row"]["moves"].split()
        assert hist[: len(prefix)] == prefix and hist[len(prefix)] == r["row"]["move"]
        for k in WEIGHTS[:: 1 if i % 2 == 0 else -1]:
            dest = d / "played" / f"{i:03}-{k}.json"
            first = r["chosen"][k]
            if dest.exists():
                result = json.loads(dest.read_bytes())
                assert (
                    result["key"] == key and result["weight"] == k and result["moves"][0] == first
                )
                continue
            with ExitStack() as stack:
                players = [stack.enter_context(engine(api, player_config, False)) for _ in range(2)]
                result = follow(api, players, prefix, [first], 20000, RULES)
            with dest.open("x") as f:
                json.dump(dict(key=key, weight=k, **result), f, separators=(",", ":"))
        print(i + 1, flush=True)


def contrasts(scores, first):
    win = np.array(scores, dtype=float)
    assert win.shape == (len(first), 2)
    low = win.copy()
    high = win.copy()
    low[win == -1] = 0
    high[win == -1] = 1
    idx = np.arange(len(first))
    other = 1 - first
    delta = 0.5 * (high + low)
    return dict(
        score=[float(delta[idx, i].mean()) for i in (first, other)],
        results=[[int((win[idx, i] == s).sum()) for s in (1, 0, 0.5, -1)] for i in (first, other)],
        diff=paired(delta[idx, first] - delta[idx, other]),
        bounds=[
            float((a[idx, first] - b[idx, other]).mean()) for a, b in ((low, high), (high, low))
        ],
    )


def report(d, referee, records):
    lines = []
    score = []
    captures = []
    plies = 0
    examples = []
    zero = 0
    for i, r in enumerate(records):
        pair = []
        for k in WEIGHTS:
            rec = json.loads((d / "played" / f"{i:03}-{k}.json").read_bytes())
            assert (
                rec["key"] == [r["game"], r["stage"]]
                and rec["weight"] == k
                and rec["moves"][0] == r["chosen"][k]
            )
            moves = r["row"]["moves"].split() + rec["moves"]
            st = rec["status"]
            lines.append(json.dumps(dict(moves=moves, status=st, rules=RULES)))
            plies += len(moves)
            zero += len(rec["depth_zero"]) if "depth_zero" in rec else 0
            assert st == "ongoing" or st.startswith(("win black ", "win white ", "draw "))
            pair.append(
                -1
                if st == "ongoing"
                else 0.5
                if st.startswith("draw ")
                else int(st.split()[1] == ("black", "white")[r["row"]["player"]])
            )
        score.append(pair)
        j = flags(r)["included"]
        captures.append(j)
        target = r["targets"][r["chosen"][WEIGHTS[j]]]
        examples.append(
            dict(
                key=rec["key"],
                source=r["row"]["source"],
                capture=WEIGHTS[j],
                target=target,
                score=pair,
            )
        )
    assert len(lines) == len(list((d / "played").glob("*.json"))) == len(records) * 2
    test = subprocess.run(
        [referee], input="\n".join(lines) + "\n", text=True, capture_output=True, check=True
    )
    assert test.stdout.strip() == f"{len(lines)} {plies}"
    out = dict(
        n=len(records),
        plies=plies,
        zero=zero,
        included=sum(captures),
        mixed=sum(not set(r["target"]) <= {"P", "I"} for r in examples),
        weights=contrasts(score, np.zeros(len(score), dtype=int)),
        capture=contrasts(score, np.array(captures)),
        games=examples,
    )
    with (d / "outcomes.json").open("x") as f:
        json.dump(out, f, allow_nan=False)


if __name__ == "__main__":
    assert contrasts([[1, 0], [0, 1], [0.5, 0.5]], np.array([0, 1, 1]))["diff"][0] == 2 / 3
    assert contrasts([[-1, 0], [1, -1]], np.array([0, 0]))["bounds"] == [0, 1]
    root = Path(sys.argv[2])
    rows = list(matched(root / "self"))
    if sys.argv[1] == "summarize":
        summarize(root, rows)
    else:
        records = select(rows)
        assert [[r["game"], r["stage"]] for r in records] == json.loads(
            (root / "choices.json").read_bytes()
        )["keys"]
        if sys.argv[1] == "play":
            play(root, Path(sys.argv[3]), Path(sys.argv[4]), records)
        elif sys.argv[1] == "report":
            report(root, Path(sys.argv[3]), records)
        else:
            raise ValueError(sys.argv)
