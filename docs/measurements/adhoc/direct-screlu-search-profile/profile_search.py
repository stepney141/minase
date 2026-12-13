"""Filter inline-resolved samples to root search and audit per-node counters."""
from collections import Counter
from contextlib import redirect_stdout
import io
from pathlib import Path
import re
import runpy
import subprocess
import sys


def stats(prefix):
    def lines(extension):
        return prefix.with_suffix(extension).read_text().splitlines()

    def trace(extension):
        return [s.partition(" elapsed=")[0] for s in lines(extension)
                if s.startswith(("info string position=", "info string summary:"))]
    controls = trace(".bench")
    if len(controls) != 16 or any(controls != trace(e) for e in (".prof", ".stats")):
        raise ValueError("search changed")
    print(prefix.name, controls[-1])
    fields = [dict(t.split("=") for t in s.split()[3:])
              for s in lines(".stats") if s.startswith("info string stats: ")]
    if len(fields) != 16:
        raise ValueError(len(fields))
    for s in fields:
        if s["tt_probes"] != s["normal_nodes"] or s["quiesce_tt_probes"] != s["quiesce_nodes"]:
            raise ValueError("unprobed nodes")
    for k in ("normal_nodes", "quiesce_nodes", "tt_hits", "tt_cutoffs",
              "quiesce_tt_hits", "quiesce_tt_cutoffs", "beta_cutoffs", "first_move_beta_cutoffs"):
        if sum(int(v[k]) for v in fields[:-1]) != int(fields[-1][k]):
            raise ValueError(k)
        print(k, fields[-1][k])


def profile(script, binary, prefix):
    stats(prefix)
    data = str(prefix.with_suffix(".data"))
    tids = Counter(subprocess.check_output(
        ["perf", "script", "-i", data, "--hide-call-graph", "--no-inline", "-F", "tid"],
        text=True).split())
    sys.argv = [script, data, binary, "--top", "10"]
    with redirect_stdout(io.StringIO()) as out:
        report = runpy.run_path(script)
    print(out.getvalue().strip())
    if (not report["offset"] or not report["keys"] or report["proc"].returncode
            or report["res"].returncode or len(report["keys"]) != len(report["stacks"])):
        raise ValueError("check symbol resolution")
    users = report["allusers"]
    if sum(tids.values()) != len(users) or len(users) != report["total"]:
        raise ValueError((tids, len(users), report["total"]))
    print("samples by thread", sorted(tids.values(), reverse=True))
    entry = re.compile("::(search_iteration|search_root|negamax|quiesce)$")
    searches = [u for u in users if any(entry.search(f) for f in u)]
    print("in search", len(searches), "out of", len(users))
    if len(searches) < 0.5 * len(users):
        raise ValueError(Counter(u[-1] for u in users).most_common(6))
    for key in ("::quiesce$", "MovePicker.*::next$", "QsearchBuffers.*::next$",
                "::evaluate_at$", "::ensure_accumulator$", "DirectNetwork.*::breakdown$",
                "LayerStackNetwork.*::dense$", "TranspositionTable.*::probe$", "::see_prunes$",
                "::quiet_move_delta$"):
        rx = re.compile(key)
        n = sum(any(rx.search(f) for f in u) for u in searches)
        print("inclusive", key, n, f"{n / len(searches):.3%}")
    for f, n in Counter(u[0] for u in searches).most_common(10):
        print("self", n, f"{n / len(searches):.3%}", f[:135])


if __name__ == "__main__":
    script, binary, *prefixes = sys.argv[1:]
    for prefix in prefixes:
        profile(script, binary, Path(prefix))
