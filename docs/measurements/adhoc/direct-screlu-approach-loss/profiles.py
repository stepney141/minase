"""Recheck the saved training records, then use one executable for all five probes."""

import json
import runpy
import sys
from hashlib import sha256
from pathlib import Path

TAGS = ("a", "b", "c", "d", "kl129", "gen3")


def configs():
    base = Path("data/nnue-loss-and-layerstack-revision")
    data = json.loads(Path(__file__).with_name("sources.json").read_bytes())
    files = {}
    notes = {}
    for tag in TAGS:
        item = data[tag]
        src = base / item["folder"]
        model = src / "nnue.bin"
        cfg = (src / "config.json").read_bytes()
        assert sha256(cfg).hexdigest() == item["config"]
        assert sha256(model.read_bytes()).hexdigest() == item["model"]
        files[tag] = model, item["model"]
        notes[tag] = json.loads(cfg)

    def checksums(tag):
        return [v["sha256"] for v in notes[tag]["inputs"]["files"]]

    all_books = checksums("gen3")
    assert len(all_books) == len(set(all_books)) == 129 and checksums("kl129") == all_books
    assert all(checksums(tag) == all_books[::3] for tag in TAGS[:4])
    for tag in TAGS:
        note = notes[tag]
        meta = note["architecture"]
        assert (meta["H"], meta["kind"], meta["m"]) == (256, "LayerStack", 11)
        assert meta["K_t"] == (1039.58 if tag in ("b", "d", "kl129") else 733.1159421542734)
        if tag == "gen3":
            assert meta["feature_set"] == "P" and "loss" not in meta
        else:
            assert meta["feature_set"] == "A"
            assert meta["loss"] == ("mse" if tag in ("a", "b") else "kl")
        settings = note["settings"]
        assert settings["seed"] == (1 if tag == "gen3" else 2026120701)
        assert settings["buckets"] == (16 if tag == "kl129" else 1)
        if tag in TAGS[:4]:
            for section, aside in (
                ("arguments", {"loss", "output_dir", "teacher_cp_per_logit"}),
                ("architecture", {"K_t", "loss"}),
                ("settings", {"architecture", "loss", "teacher_cp_per_logit"}),
            ):

                def same(c):
                    return {k: v for k, v in c[section].items() if k not in aside}

                assert same(notes["a"]) == same(note)
        ref = notes["a" if tag in TAGS[:4] else "gen3"]["preprocessing"]
        keys = (
            "training_positions",
            "validation_positions",
            "training_indices_sha256",
            "validation_indices_sha256",
        )
        assert all(ref[k] == note["preprocessing"][k] for k in keys)
        print(tag, settings["seed"], settings["buckets"], *(ref[k] for k in keys))
    return files


def run(step, dest, gen, app, legacy_path, module):
    assert step in ("score", "search")
    script = runpy.run_path(str(app / "score.py"))
    analysis = runpy.run_path(str(gen / "search.py"))
    values = runpy.run_path(str(gen / "values.py"))
    legacy = runpy.run_path(str(legacy_path))
    api = runpy.run_path(str(module))
    rows, labels = script["read"]()
    labels = [s for s in labels if rows[s[0]]["lead"] >= 3000]
    assert len(labels) == 4621
    command = script["command"]
    commit = command.parent.name
    assert sha256(command.read_bytes()).hexdigest() == analysis["PROGRAMS"][commit]
    files = configs()
    assert files["gen3"][1] == values["DIGESTS"][3]
    for tag in TAGS[:-1]:
        net, digest = files[tag]
        path = dest / (digest + ".bin")
        if step == "score":
            path.symlink_to(net.resolve(strict=True))
            record = values["collect"](command, path, [rows[i] for i, _, _ in labels], 11)
            output = dest / (tag + ".json")
            with output.open("x") as f:
                json.dump(record, f, separators=(",", ":"))
        else:
            assert path.samefile(net)
            output = dest / (tag + ".jsonl")
            analysis["evaluate"](legacy, api, rows, labels, (tag, commit, path, digest), output)
        print(tag, sha256(output.read_bytes()).hexdigest(), flush=True)


if __name__ == "__main__":
    run(sys.argv[1], *map(Path, sys.argv[2:]))
