"""Re-evaluate the same sets of material leads before and after each table adjustment."""

import json
import runpy
import sys
from pathlib import Path


def measure(base, nets, fixed, earlier, group):
    plan = json.loads(Path(__file__).with_name("design.json").read_bytes())
    source = base / "direct-screlu-generation-leads"
    folder, trade = nets / "conversion", base / "direct-screlu-vertical-exchange"
    for name in ("study.json", "replay.py"):
        assert (folder / name).read_bytes() == (source / name).read_bytes()
    assert (earlier / "play.py").read_bytes() == (
        base / "direct-screlu-finishing-leads/play.py"
    ).read_bytes()
    records = runpy.run_path(str(source / "replay.py"))
    verified = records["verified"]
    raw = verified(folder / "probes.jsonl", plan["prior_probes"])
    probes = [s for s in map(json.loads, raw.splitlines()) if s["group"] == group]
    prior, study, _, _, cases = records["inputs"](folder, nets, earlier, group)
    assert prior["nodes"] == 20000 and prior["sets"][group]["against"] == "c"
    assert study["commit"] == plan["commit"]
    binary = Path("target/match-cache", plan["commit"], "minase")
    verified(binary, plan["binary"])
    configs = {}
    for label, digest in plan["net"].items():
        net = (fixed if label in ("gf", "uf") else nets) / (digest + ".bin")
        verified(net, digest)
        configs[label] = ({"net": digest}, binary, str(net))
    assert set(configs) == {"g", "c", "u", "uf", "gf"}
    assert all(configs[k][0]["net"] == study["converted_sha256"][k] for k in "gc")

    labels = runpy.run_path(str(source / "diagnose.py"))["assemble"](
        folder, nets, earlier, trade, group, probes
    )
    usi = runpy.run_path(str(base / "direct-screlu-resignation/replay.py"))
    engine = runpy.run_path(str(trade / "choose.py"))["engine"]
    evaluate = runpy.run_path(str(source / "probe.py"))["evaluate"]
    for i, (r, q, z) in enumerate(zip(cases, probes, labels, strict=True)):
        assert r["rules"] == "L1,L2,P0,P3,R1,E1,E3" and q["key"] == r["key"]
        assert all(z["complete"].values()) and z["cluster"] == r["cluster"]
        row = {"key": r["key"], "result": {k: z["score"][k] for k in "jv"}}
        for name, cfg in configs.items():
            with engine(usi, cfg, r["rules"]) as proc:
                # probe.py checks the sum of the output terms for each architecture.
                head = "g" if name in ("g", "gf") else "c"
                value = evaluate(usi, proc, r, head, prior["nodes"])
            if name in ("g", "c"):
                assert value == q[name], (group, i, name)
            assert value["depth"] > 0 and value["search"] is not None
            row[name] = value
        print(json.dumps(row, separators=(",", ":")), flush=True)
        if (i + 1) % 50 == 0:
            print(group, i + 1, file=sys.stderr, flush=True)


if __name__ == "__main__":
    assert __debug__ and len(sys.argv) == 6 and sys.argv[5] in ("g15", "c15")
    measure(*map(Path, sys.argv[1:5]), sys.argv[5])
