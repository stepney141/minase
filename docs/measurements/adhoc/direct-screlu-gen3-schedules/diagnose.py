"""Apply the three fixed-sample diagnostics and verify the engine can use the weights."""

import hashlib
import json
import os
import subprocess
import sys
import tempfile
from pathlib import Path


def digest(path):
    return hashlib.sha256(path.read_bytes()).hexdigest()


def read(path):
    return json.loads(path.read_bytes())


def save_net(net, checksum, directory):
    target = directory / (checksum + ".bin")
    if not target.exists():
        with tempfile.NamedTemporaryFile(dir=directory) as f:
            f.write(net.read_bytes())
            f.flush()
            os.fsync(f.fileno())
            assert digest(Path(f.name)) == checksum
            os.link(f.name, target)
    assert digest(target) == checksum
    return target


def metrics(out, net):
    removal = read(out / "removal.json")
    distribution = read(out / "distribution.json")
    moves = read(out / "moves.json")
    assert not any("error" in t for t in (moves, removal, distribution))
    for t in (removal, distribution):
        assert t["sample_count"] == 10000 and t["seed"] == 1
        assert t["input_files"] == removal["input_files"]
    indices = "sample_indices_sha256_le_i64"
    assert removal[indices] == "26c567ce297285bf6b7146328b8441dd1cee8fd455d646e31e221211a76f713d"
    assert (
        distribution[indices]
        == "48d888737f762eacd87a87baa9dac39b396419d114045cded26b31fde9d5851e"
    )
    assert removal["population_count"] == 125764 and removal["split"] == "validation"
    assert distribution["population_count"] == 2583071
    assert removal["removal_count"] == removal["reversals"]["total"] == 502075
    assert (
        removal["float_batch_vs_recomputed"]["passed"] and removal["terminal_removal_count"] == 0
    )
    (pair,) = distribution["pairs"]
    assert (
        pair["candidate"]["checksum"]
        == moves["net"]["checksum"]
        == removal["net"]["checksum"]
        == net
    )
    assert pair["baseline"]["checksum"] == moves["base"]["checksum"]
    assert moves["position_count"] == len(moves["by_position"]) == 967
    assert (
        moves["terminal_count"]
        == moves["candidate_only_count"]
        == moves["baseline_only_count"]
        == 0
    )
    rows = moves["by_position"]
    assert sum(p["matched_count"] for p in rows) == 85757
    scores = {}
    for field in ("candidate", "baseline", "candidate_minus_baseline"):
        assert all(p[field]["count"] == p["matched_count"] for p in rows)
        scores[field] = (
            sum(p[field]["mean_absolute_cp"] * p["matched_count"] for p in rows) / 85757
        )
    key = "std_ratio_candidate_over_baseline"
    return {
        "checksum": net,
        "removal_error": removal["float_vs_integer_recomputed"],
        "batch_error": removal["float_batch_vs_recomputed"]["max_absolute_cp"],
        "reversals": removal["reversals"]["count"],
        "move_mae": scores,
        "std_ratio": pair[key],
        "by_phase": [p[key] for p in pair["by_phase_q"]],
        "by_absolute": [p[key] for p in pair["by_baseline_absolute_cp"]],
        "spearman": pair["spearman_correlation"],
        "verdict": pair["verdict"],
    }


def validate_bench(bench, checksum):
    rows = bench.read_text().splitlines()
    assert rows.count("info string network_sha256 " + checksum) == 1
    assert rows.count("readyok") == 1 and rows[-1] == "info string end"
    assert not any("error" in line.lower() for line in rows)
    reports = [r for r in rows if r.startswith("info string position=")]
    assert len(reports) == 15 and all(" depth=5 " in s for s in reports)
    assert sum(r.startswith("info string summary: positions=15 depth=5 ") for r in rows) == 1


def diagnose(base, out, net, fp, machine, pst):
    corpus = Path("data/nnue-generation-iteration").resolve()
    data = corpus / "gen-3/teacher/book-0.mnsd"
    human = corpus / "diag-positions/human-1000/teacher.mnsd"
    assert digest(data) == "a20993292289cb4241ecb7138c9a632505b6b680ccb677c966fcb7a75b05d2b2"
    assert digest(human) == "17cc567a859ab6277c978f61e5a1d222b58c1a7a6b0117b7db8a44435c5d0e7f"
    assert digest(pst) == "efe2c1455f19c1b019051d672d37204e714ed1043daec88b44422c3a7f780c53"
    out.mkdir()
    sample = ["--data", data, "--sample", "10000", "--seed", "1"]
    trainer = base / "minase-trainer"
    args = {
        "removal": ["--float", fp, "--net", net, *sample],
        "distribution": ["--pair", "trial", pst, net, *sample],
        "moves": ["--net", net, "--base", pst, "--positions", human],
    }
    for name, flags in args.items():
        cmd = [trainer, "diag", "nnue-" + name, *flags, "--output", out / (name + ".json")]
        subprocess.run(cmd, check=True)
    checksum = digest(net)
    summary = metrics(out, checksum)
    nas = Path("/mnt/synology_nas")
    assert os.path.ismount(nas)
    archived = save_net(net, checksum, nas / "minase/nnue/nets")
    commands = (
        f"usi\nsetoption name RuleSet value lishogi\nsetoption name EvalFile value {archived}\n"
    )
    commands += "isready\nbench depth 5\nquit\n"
    bench = out / "bench.txt"
    with bench.open("x") as f:
        subprocess.run(
            [machine, "--protocol", "usi"],
            input=commands,
            text=True,
            stdout=f,
            stderr=subprocess.STDOUT,
            check=True,
        )
    validate_bench(bench, checksum)
    with (out / "metrics.json").open("x") as f:
        json.dump(summary, f, ensure_ascii=False, indent=2, allow_nan=False)
    print(checksum, summary["reversals"], summary["std_ratio"], flush=True)


def run(base, source, arm, dest, pst):
    policy = read(source / "policy.json")
    contrasts = read(source / "contrasts.json")
    assert digest(base / "minase-trainer") == policy["trainer"]
    settings = contrasts["settings"]
    machine = Path("target/match-cache").resolve() / settings["commit"] / "minase"
    assert digest(machine) == settings["binary"]
    if arm == "G":
        net = base / "g-b.bin"
        assert digest(net) == contrasts["fixed"]["g"]
        diagnose(base, dest / arm, net, base / "positions/reference.npz", machine, pst)
        return
    assert arm in policy["runs"]
    path = base / "verified" / arm
    data = read(path / "report.json")
    out = dest / arm
    out.mkdir()
    checks = {}
    for label, sha in sorted(data["networks"].items()):
        j = int(label)
        if j == 0:
            continue
        assert j in (4, 8, data["selection"]["best"], data["selection"]["patience"])
        ratio = data["losses"][j] / min(data["losses"][1 : j + 1])
        net = path / f"{j}.bin"
        assert digest(net) == sha
        checks[label] = {"ratio": ratio, "eligible": ratio <= 1.02, "sha": sha}
        print(arm, label, checks[label], flush=True)
        if ratio <= 1.02:
            fp = base / (arm + "-checkpoints") / f"{j}.npz"
            diagnose(base, out / label, net, fp, machine, pst)
    with (out / "checks.json").open("x") as f:
        json.dump(checks, f, indent=2, allow_nan=False)


if __name__ == "__main__":
    assert __debug__ and len(sys.argv) == 5
    root = Path(sys.argv[1]).resolve()
    run(root, Path(__file__).resolve().parent, sys.argv[2], Path(sys.argv[3]), Path(sys.argv[4]))
