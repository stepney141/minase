"""Cross-check the grouping, score orientation and paired resampling on small examples."""

import runpy
from pathlib import Path

import numpy as np

BASE = Path(__file__).parent
loss = runpy.run_path(str(BASE / "loss.py"))
check = loss["check"]
r = np.zeros(12, dtype=check["DTYPE"])
r["teacher"] = [0, 1499, -1500, 3000, -2999, -3000, 0, -1, 2, 10, 0, 0]
r["game"] = [1] * 3 + [4] * 5 + [6] * 4
r["scores"]["real"][:, 2] = r["teacher"]
r["scores"]["integer"][:, 2] = r["teacher"]
r["scores"]["integer"][:, 0] = -r["teacher"]
x = loss["reduce"](r).reshape(3, 3, -1)
np.testing.assert_array_equal(x[:, :, 0], [[2, 1, 0], [2, 1, 2], [4, 0, 0]])
assert np.max(x[:, :, 5:7]) < 1e-12
assert x[1, 2, 2] > x[1, 2, 1] > 0
v = np.array([[1, 5], [2, 4], [3, 8]])
draws = np.vstack(list(loss["resample"](v)))
rng = np.random.default_rng(1)
expected = rng.integers(0, 3, size=(2000, 3))
np.testing.assert_array_equal(draws[0], v.sum(axis=0))
np.testing.assert_array_equal(draws[1:], v[expected].sum(axis=1))
print("paired validation bootstrap verified")
fit = runpy.run_path(str(BASE / "summary.py"))
rng = np.random.default_rng(89)
clusters = np.repeat(np.arange(55), [1 + i % 7 for i in range(55)])
x = np.column_stack([np.ones(len(clusters)), rng.normal(size=(len(clusters), 3))])
y = rng.normal(size=(len(clusters), 5))
stats = fit["cross_products"](clusters, x, y)
z = fit["estimates"](stats, 4)
exact = np.linalg.lstsq(x, y, rcond=None)[0]
np.testing.assert_allclose(z[0], exact, atol=1e-12)
draw = np.random.default_rng(1).integers(0, 55, size=(4, 55))
for i, v in enumerate(draw, 1):
    sample = np.concatenate([np.flatnonzero(clusters == j) for j in v])
    beta = np.linalg.lstsq(x[sample], y[sample], rcond=None)[0]
    np.testing.assert_allclose(z[i], beta, atol=1e-12)
print("grouped least squares matched direct fits")

s = np.zeros(15, dtype=check["DTYPE"])
s["game"] = np.repeat([0, 1, 2], 5)
s["lead"] = [
    -3001,
    -3000,
    -2999,
    -1500,
    -1499,
    0,
    1499,
    1500,
    2999,
    3000,
    4499,
    4500,
    5999,
    6000,
    9000,
]
s["near"] = [0, 1, 2, 3, 4] * 3
s["defend"] = [5, 1, 2, 3, 4] * 3
s["teacher"] = -2400
s["scores"]["integer"][:, 1] = 1700
s["scores"]["real"][:, 5] = -100.5
sub = {k: (sign, rows) for k, sign, rows in fit["subsets"](s, False)}
assert [len(sub[k][1]) for k in ("behind", "trailing", "middle", "ahead", "advantage")] == [
    2,
    2,
    3,
    2,
    6,
]
a, b = fit["oriented"](sub["behind"][1], -1)
np.testing.assert_array_equal(a[0], [1, 3.001, 5, 0])
np.testing.assert_array_equal(b[0, [0, 2, 13]], [2400, -1700, 100.5])
np.testing.assert_allclose(b[:, 15:], check["probability"](b[:, :15]))
assert 1 > b[0, 15] > 0.95
np.testing.assert_array_equal(np.flatnonzero(fit["support"](a)), [1, 4])
a, b = fit["oriented"](sub["advantage"][1], 1)
np.testing.assert_array_equal(np.flatnonzero(fit["support"](a)), [0, 4, 6, 7, 13, 19])
sub_hist = list(fit["subsets"](s, True))
assert len(sub_hist) == 1
np.testing.assert_array_equal(sub_hist[0][2], sub["advantage"][1])
q = np.zeros(850, dtype=check["DTYPE"])
q["game"] = np.repeat(np.arange(85), 10)
q["lead"] = rng.integers(3000, 12000, len(q))
q["near"] = rng.integers(0, 9, len(q))
q["defend"] = rng.integers(0, 11, len(q))
q["ply"] = rng.integers(90, 200, len(q))
q["number"] = rng.integers(9, 37, len(q))
q["opponent"] = rng.integers(9, 37, len(q))
q["teacher"] = q["lead"] + 125 * q["near"].astype(int) - 167 * q["defend"].astype(int)
q["scores"]["integer"][:] = q["teacher"][:, None] + 16 * q["near"].astype(int)[:, None] - 4
q["scores"]["real"][:] = q["scores"]["integer"] - 1
q["teacher"][1] = -28999
out = fit["summarize"]([q[:200], q[200:]], True)["groups"]["advantage"]
assert out["clusters"] == 85 and out["records"] == 850 and out["interior"]["records"] == 849
for spec in ("base", "adjusted"):
    z = out["interior"][spec]
    np.testing.assert_allclose(z["models"]["teacher"]["near"], 125, atol=1e-8)
    np.testing.assert_allclose(z["contrasts"]["g-teacher"]["near"], 16, atol=1e-8)
    np.testing.assert_allclose(z["contrasts"]["g-real_g"]["near"], 0, atol=1e-8)
    np.testing.assert_allclose(z["models"]["y"]["normalized"], 141, atol=1e-8)
print("orientation, bands, support, score limits and conditional slopes verified")
