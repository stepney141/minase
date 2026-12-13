"""Split the prespecified paired placement comparison by reference group and role."""
from pathlib import Path
import runpy
import sys

import numpy as np


def metrics(histogram, distance):
    tv = distance.tv(histogram)
    if not np.isfinite(tv).all():
        raise ValueError("empty group, phase or piece type")
    return np.r_[tv.mean(), tv.mean(axis=(1, 2)), tv.mean(axis=(0, 2)), tv.mean(axis=(0, 1)),
                 list(api["placement_rates"](histogram).values())]


def summarize(histograms, distance, weights):
    # Exact integer counts represented in float64, use one shared draw per pair.
    values = histograms.astype(np.float64)
    n = len(values)
    if not (0 <= values.min() and n * values.max() < 2**53):
        raise ValueError("counts outside exact range")
    samples = (weights @ values.reshape(n, -1)).reshape(-1, *values.shape[1:])
    np.testing.assert_array_equal(samples[0], np.sum(histograms, axis=0))
    return np.stack([metrics(s, distance) for s in samples])


def main(directory, names):
    counts = api["load_counts"](directory)
    distance = api["Distance"](counts)
    for group in api["REFERENCES"]:
        histogram = api["group_histogram"](counts, group)
        print(group, api["placement_rates"](histogram))
    labels = ["M", *api["REFERENCES"], *api["PHASES"],
              *(api["NAMES"][kind] for kind in api["KINDS"]), *(p[0] for p in api["PLACEMENTS"])]
    n = 200
    rng = np.random.default_rng(api["BOOTSTRAP_SEED"])
    weights = np.stack([np.ones(n)] + [np.bincount(rng.integers(0, n, n), minlength=n)
                                        for _ in range(api["RESAMPLES"])])
    for j, name in enumerate(names):
        numbers, seeds, candidate, baseline = api["load_run"](directory, name)
        np.testing.assert_array_equal(numbers, np.arange(1, n + 1))
        if j == 0:
            openings = seeds
        np.testing.assert_array_equal(seeds, openings)
        results = [summarize(h, distance, weights) for h in (candidate, baseline)]
        if j == 0:
            controls = results
        for role, ref, obs in zip(("candidate", "baseline"), controls, results, strict=True):
            delta = obs - ref
            intervals = np.percentile(delta[1:], [2.5, 97.5], axis=0)
            print(name, role, "observed, difference, lower, upper")
            for k, label in enumerate(labels):
                print(label, *(f"{x:.6f}" for x in (obs[0, k], delta[0, k], *intervals[:, k])))


if __name__ == "__main__":
    script, directory, *names = sys.argv[1:]
    api = runpy.run_path(script)
    main(Path(directory), names)
