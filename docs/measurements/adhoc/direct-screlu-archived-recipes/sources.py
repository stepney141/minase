"""Check each comparison against the recorded training inputs and exported weights."""

import json
import runpy
import sys
from hashlib import sha256
from pathlib import Path


def digest(data):
    return sha256(data).hexdigest()


def file_hash(path):
    with path.open("rb") as f:
        check = sha256()
        while data := f.read(1 << 20):
            check.update(data)
        return check.hexdigest()


def split(c):
    prep = c["preprocessing"]
    return {
        key: prep[key]
        for key in (
            "training_indices_sha256",
            "validation_indices_sha256",
            "training_positions",
            "validation_positions",
        )
    }


def inputs(c):
    return [row["sha256"] for row in c["inputs"]["files"]]


def check_books(source, old):
    books = json.loads((source / "tatara-p-repair-20261119/books.json").read_bytes())
    assert len(books) == 30
    items = old["inputs"]["files"]
    assert len(items) == len(books)
    assert sum(row[4] for row in books) == 222636
    for (src, before, dst, after, games, entries), item in zip(books, items, strict=True):
        assert Path(src).name == Path(item["path"]).name
        h = item["header"]
        assert (h["game_count"], h["entry_count"]) == (games, entries)
        assert file_hash(source / "nnue-lr-schedule-gen" / Path(src).name) == before
        assert file_hash(source / "tatara-p-repair-20261119/books" / Path(dst).name) == after
    return [row[3] for row in books]


def inspect(dest, past):
    data = Path("data")
    early = data / "nnue-early-stop-analysis-20261123"
    decay = data / "nnue-decay-to-end"
    series = data / "nnue-generation-iteration"
    alt = data / "nnue-loss-and-layerstack-revision"
    paths = {
        "a": early / "A-base",
        "b": early / "B-cos4",
        "s": early / "C-seed2",
        "x": decay / "gen1-current",
        "y": decay / "gen1-candidate",
        "t": series / "gen-1/train",
        "g": series / "gen-3/train",
        "m": data / "tatara-p-repair-20261119/new-13",
        "n": data / "tatara-p-repair-20261119/new-25",
        "j": alt / "phase0-jcsa30-v4",
        "f": alt / "c-star-full",
        "w": data / "nnue-teacher-without-adjudication/train-candidate-seed1/gen-3/train",
        **{"q" + z: alt / f"c1{z}-43" for z in "abcd"},
    }
    config = {k: json.loads((p / "config.json").read_bytes()) for k, p in paths.items()}
    reports = {k: json.loads((p / "summary.json").read_bytes()) for k, p in paths.items()}
    for group, size in [
        ("absxyt", 43),
        ("mnj", 30),
        ("gf", 129),
        (["qa", "qb", "qc", "qd"], 43),
    ]:
        base = config[group[0]]
        assert len(inputs(base)) == len(set(inputs(base))) == size
        for k in group[1:]:
            assert inputs(config[k]) == inputs(base)
            assert split(config[k]) == split(base)
    assert inputs(config["qa"]) == inputs(config["g"])[::3]
    assert len(inputs(config["w"])) == 129
    assert not set(inputs(config["w"])) & set(inputs(config["g"]))
    old = json.loads((data / "nnue-early-best-epoch/no-lookahead/config.json").read_bytes())
    assert split(old) == split(config["j"])
    assert check_books(data, old) == inputs(config["j"])

    a, b = config["a"], config["b"]
    for field in ("architecture", "preprocessing", "inputs"):
        assert a[field] == b[field]
    for field in ("settings", "arguments"):
        slow, fast = a[field].copy(), b[field].copy()
        if field == "arguments":
            for d in slow, fast:
                del d["output_dir"]
        assert slow.pop("lr_schedule") == dict(
            kind="cosine", floor=0.027, horizon_superbatches=405.66562824506747
        )
        assert fast.pop("lr_schedule") == dict(
            kind="cosine", floor=0.027, horizon_superbatches=24.0
        )
        assert slow == fast
    assert config["s"]["settings"] == a["settings"] | {"seed": 2}
    for field in ("architecture", "preprocessing", "inputs"):
        assert config["s"][field] == a[field]
    one, two = (paths[k] / "training.jsonl" for k in "mn")
    assert config["m"]["settings"] == config["n"]["settings"]
    assert two.read_bytes().startswith(one.read_bytes())
    for k in "abs":
        assert reports[k]["completed_steps"] == 23112
        assert reports[k]["selected_superbatch"] == 24
    initial = []
    for k in "ab":
        with (paths[k] / "training.jsonl").open() as f:
            row = json.loads(next(f))
        initial.append((row["validation_loss"], row["statistics"]))
    assert initial[0] == initial[1]
    assert config["g"]["settings"] == config["w"]["settings"] | {"batches_per_superbatch": 9565}
    assert config["x"]["architecture"] == config["y"]["architecture"]
    for k in "xy":
        assert config[k]["settings"]["seed"] == 1
    assert [reports[k]["selected_superbatch"] for k in "xytg"] == [4, 8, 3, 8]
    for z in "abcd":
        s = config["q" + z]["settings"]
        assert s == config["qa"]["settings"] | {
            "loss": "mse" if z in "ab" else "kl",
            "teacher_cp_per_logit": 733.1159421542734 if z in "ac" else 1039.58,
            "architecture": config["qa"]["settings"]["architecture"]
            | {
                "loss": "mse" if z in "ab" else "kl",
                "K_t": 733.1159421542734 if z in "ac" else 1039.58,
            },
        }

    reference = (data / "strength-20261213/networks" / (past["GEN3"] + ".bin")).read_bytes()
    assert digest(reference) == past["GEN3"]
    result = {}
    for key, folder in paths.items():
        raw = (folder / "nnue.bin").read_bytes()
        c = config[key]
        s = c["settings"]
        r = reports[key]
        net = past["rename"](raw, reference) if c["architecture"]["feature_set"] == "P" else raw
        assert net[:204] == reference[:204] and net[206:214] == reference[206:214]
        assert net[204:206] == str(c["architecture"]["m"]).encode("ascii")
        if key == "g":
            assert net == reference
        if key == "n":
            assert net == (alt / "phase0-new25-a.bin").read_bytes()
        if key == "j":
            assert net == raw
        end = {"m": 13, "n": 25}[key] if key in ("m", "n") else r["selected_superbatch"]
        if key in ("m", "n"):
            assert r["completed_superbatches"] == end and "selected_superbatch" not in r
        result[key] = dict(
            source=str(folder),
            raw_sha256=digest(raw),
            sha256=digest(net),
            inputs=len(inputs(c)),
            input_digest=digest(bytes.fromhex("".join(inputs(c)))),
            split=split(c),
            seed=s["seed"],
            batch=s["batch"],
            steps=s["batches_per_superbatch"] * end,
            schedule=s["lr_schedule"],
            teacher_scale=c["architecture"]["K_t"],
            output_divisor=c["architecture"]["m"],
            config_sha256=file_hash(folder / "config.json"),
            summary_sha256=file_hash(folder / "summary.json"),
        )
        with (dest / (digest(net) + ".bin")).open("xb") as f:
            f.write(net)
    for key, h in {
        "c": "d7a1edb63e8acab062eb24cc52fb137a610ffc8a94243c7a75f42c89e13f5451",
        "u": "d45c5cb256bf20f9aa9c5357154eed5296e88c820f2f96edd00423cfdb505264",
        "v": "2a5925b289d966f57d7e85e2cc779d8c2d03fbc702eaaff33c7ece538442b27b",
    }.items():
        source = data / "direct-screlu-evaluation" / (h + ".bin")
        net = source.read_bytes()
        assert digest(net) == h
        result[key] = dict(source=str(source), sha256=h)
        with (dest / (h + ".bin")).open("xb") as f:
            f.write(net)
    print(json.dumps(result, indent=2, sort_keys=True))


if __name__ == "__main__":
    dest, tool = sys.argv[1:]
    inspect(Path(dest), runpy.run_path(tool))
