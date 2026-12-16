"""Compute paired projections of labels and predictions, retaining the game as sampling unit."""

import json
import runpy
import sys
from pathlib import Path

import numpy as np

HERE = Path(__file__).parent
loss = runpy.run_path(str(HERE / "loss.py"))
check = loss["check"]
KEYS = loss["KEYS"]
OUTCOMES = ["teacher"] + KEYS + ["real_" + k for k in KEYS]
COMP = [(k, "teacher") for k in KEYS] + loss["PAIRS"] + [("g", "real_g")]


def cross_products(cluster, x, y):
    # One row per cluster. Omit no observations inside an eligible stratum.
    assert len(x) == len(y) == len(cluster) and np.all(cluster[1:] >= cluster[:-1])
    starts = np.unique(cluster, return_index=True)[1]
    both = np.hstack([x, y])
    blocks = [np.add.reduceat(col[:, None] * both, starts, axis=0) for col in x.T]
    return np.hstack(blocks)


def estimates(stats, width):
    sufficient = np.vstack(list(loss["resample"](stats))).reshape(2001, width, -1)
    b = np.linalg.solve(sufficient[:, :, :width], sufficient[:, :, width:])
    assert np.isfinite(b).all()
    return b


def report(b):
    keys = OUTCOMES
    n = len(keys)
    assert b.shape[2] == n * 2
    scale = b[:, 1, :n] / 1000
    own = b[:, 2, :n]
    prob = 100 * b[:, 2, n:]
    ci = loss["summarize"]
    positive = scale.min(axis=0) > 0
    norm = np.divide(own, scale, out=np.full_like(own, np.nan), where=positive[None, :])

    def describe(i):
        return dict(
            slope=ci(scale[:, i]),
            near=ci(own[:, i]),
            prob=ci(prob[:, i]),
            normalized=ci(norm[:, i]) if positive[i] else None,
        )

    def diff(a, b):
        i, j = keys.index(a), keys.index(b)
        return dict(
            near=ci(own[:, i] - own[:, j]),
            prob=ci(prob[:, i] - prob[:, j]),
            normalized=ci(norm[:, i] - norm[:, j]) if positive[i] and positive[j] else None,
        )

    return dict(
        models={k: describe(i) for i, k in enumerate(keys)},
        contrasts={a + "-" + b: diff(a, b) for a, b in COMP},
    )


def external(file):
    samples = sorted(check["read"](file), key=lambda s: s["group"])
    assert len(samples) == 8359 and len({r["group"] for r in samples}) == 20
    a = np.zeros(len(samples), dtype=check["DTYPE"])
    for f in ("lead", "near", "defend", "theirs", "ours", "number", "opponent", "ply", "teacher"):
        a[f] = [r[f] for r in samples]
    a["game"] = [r["group"] for r in samples]
    scores = np.array([r["scores"] for r in samples])
    a["scores"]["real"] = scores[:, :, 0]
    a["scores"]["integer"] = scores[:, :, 1]
    assert np.isfinite(scores).all()
    return a


def oriented(r, sign):
    if sign == 1:
        near, other = r["near"], r["defend"]
    else:
        assert sign == -1
        near, other = r["defend"], r["near"]
    x = np.column_stack([np.ones(len(r)), sign * r["lead"] / 1000, near, other])
    cp = sign * np.column_stack([r["teacher"], r["scores"]["integer"], r["scores"]["real"]])
    y = np.column_stack([cp, check["probability"](cp)])
    return x, y


def support(x):
    margin = x[:, 1] * 1000
    assert np.all(margin >= 3000)
    a = np.searchsorted([4.5, 6.0, 9.0], x[:, 1], side="right")
    b = np.minimum(x[:, 2].astype(int), 4)
    bins = a * 5 + b
    return np.bincount(bins, minlength=20)


def subsets(r, historical):
    m = r["lead"]
    for name, sign, eligible in [
        ("advantage", 1, m >= 3000),
        ("behind", -1, m <= -3000),
        ("ahead", 1, (m >= 1500) & (m < 3000)),
        ("trailing", -1, (m <= -1500) & (m > -3000)),
        ("middle", 1, np.abs(m) < 1500),
    ]:
        if historical and name != "advantage":
            continue
        if np.any(eligible):
            yield name, sign, r[eligible]


def moments(r, sign):
    x, y = oriented(r, sign)
    z = np.column_stack([x, r["ply"] / 100.0, (r["number"] + r["opponent"]) / 10.0])
    # Sum Cp, conversion and design cross products within each contributing game.
    return cross_products(r["game"], z, y)


def fits(parts):
    stats = np.vstack(parts)
    data = stats.reshape(len(stats), 6, -1)
    reduced = np.concatenate([data[:, :4, :4], data[:, :4, 6:]], axis=2)
    assert np.min(stats[:, 0]) > 0
    count = int(stats[:, 0].sum())
    full = estimates(stats, 6)
    simple = estimates(reduced.reshape(len(data), -1), 4)
    mean = data[:, 0, 6:].sum(axis=0) / count
    own_errors = {k: float(mean[i] - mean[0]) for i, k in enumerate(OUTCOMES) if i}
    return dict(
        records=count,
        clusters=len(stats),
        mean_label=float(mean[0]),
        signed_error=own_errors,
        base=report(simple),
        adjusted=report(full),
    )


def summarize(blocks, historical):
    stats = {}
    bins = {}
    hist = {}
    extremes = {}
    limits = {}
    n = 0
    for r in blocks:
        n += len(r)
        assert np.all(np.abs(r["teacher"].astype(int)) < 29000)
        for name, sign, section in subsets(r, historical):

            def add(label, rr):
                stats.setdefault(label, []).append(moments(rr, sign))

            add(name, section)
            x, y = oriented(section, sign)
            score = abs(y[:, 0])
            counts = np.array([len(score)] + [int((score >= t).sum()) for t in (4000, 4250, 28999)])
            hist.setdefault(name, np.zeros(4, dtype=int))[:] += counts
            ranges = np.array([y.min(axis=0), y.max(axis=0)])[:, : len(OUTCOMES)]
            if name in extremes:
                prev = extremes[name]
                ranges = np.array([np.minimum(prev[0], ranges[0]), np.maximum(prev[1], ranges[1])])
            extremes[name] = ranges
            limits.setdefault(name, np.zeros(len(OUTCOMES), dtype=int))[:] += (
                abs(y[:, : len(OUTCOMES)]) >= 28999
            ).sum(axis=0)
            if name in ("advantage", "behind"):
                bins.setdefault(name, np.zeros(20, dtype=int))[:] += support(x)
                # Pre-aggregate the alternative separately. No new cuts at the adjudication score.
                if np.any(score < 28999):
                    add(name + "_interior", section[score < 28999])
    result = {}
    for name, h in hist.items():
        group = fits(stats.pop(name))
        assert h[0] == group["records"] and h[-1] == limits[name][0]
        group.update(
            label_frequency=h.tolist(),
            extrema=dict(zip(OUTCOMES, extremes[name].T.tolist(), strict=True)),
            at_limit=dict(zip(OUTCOMES, limits[name].tolist(), strict=True)),
        )
        if name in bins:
            assert h[0] == bins[name].sum()
            group.update(support=bins[name].reshape(4, 5).tolist())
            interior = stats.pop(name + "_interior")
            if h[-1] > 0:
                alt = fits(interior)
                assert alt["records"] == h[0] - h[-1]
                group.update(interior=alt)
        result[name] = group
    assert not stats
    total = sum(g["records"] for g in result.values())
    if historical:
        assert set(result) == {"advantage"} and total <= n
    else:
        assert len(result) == 5 and total == n
    return dict(records=n, used=total, groups=result)


def main(folder, sample):
    assert __debug__
    if sample == "hachu":
        result = summarize([external(folder / "other-1.json")], True)
    else:
        assert sample in ("1", "3")
        inp = folder / "all"
        meta = check["read"](inp / f"checked-{sample}.json")
        blocks = (check["rows"](inp / sample, i) for i in range(meta["files"]))
        result = summarize(blocks, False)
        assert result["records"] == meta["positions"]
    print(json.dumps(result, allow_nan=False))


if __name__ == "__main__":
    main(Path(sys.argv[1]), sys.argv[2])
