"""Locate the hot transposition-table loads in the recorded x86-64 profile."""
from collections import Counter, defaultdict
from contextlib import redirect_stdout
import io
from pathlib import Path
import re
import runpy
import subprocess
import sys


def read(*args):
    return subprocess.check_output(args, text=True)


def sites(binary):
    # Require the actual layout of both inlined probes. Reinspect after a compiler change.
    addresses = {}
    for line in read("nm", "-C", binary).splitlines():
        match = re.fullmatch(r"([0-9a-f]+) t <minase::search::alphabeta::searcher::Searcher>::(negamax|quiesce)", line)
        if not match:
            continue
        start = int(match[1], 16)
        code = read("objdump", "-d", "-M", "intel", "--no-show-raw-insn",
                    f"--start-address={start}", f"--stop-address={start+550}", binary)
        instructions = [(int(s[1], 16), s[2]) for s in
                        re.finditer(r"^\s*([a-f0-9]+):\s+(.+)$", code, re.M)]
        shift, = [j for j, (_, text) in enumerate(instructions) if re.match(r"shr\s+\w+,0x3c$", text)]
        load, move = instructions[shift - 2:shift]
        if "QWORD PTR [" not in load[1] or not move[1].startswith("mov "):
            raise ValueError(code)
        compare = next(j for j in range(shift, len(instructions)) if instructions[j][1].startswith("cmp "))
        branches = [j for j in range(shift, compare + 2) if instructions[j][1].startswith("j")]
        if [instructions[j][1].split()[0] for j in branches] != ["jne", "jne", "je", "jne"]:
            raise ValueError(code)
        addresses[load[0]] = "load"
        addresses[move[0]] = "after_load"
        fields = ("reserved", "no_value", "bound", "key")
        tests = (shift, branches[1] - 1, branches[2] - 1, compare)
        patterns = (r"shr\s+\w+,0x3c$", r"shr\s+\w+,0x3b$", r"and\s+\w+,0x3$", r"cmp ")
        for j, k, field, pat in zip(branches, tests, fields, patterns, strict=True):
            if not re.match(pat, instructions[k][1]) or k >= j:
                raise ValueError(code)
            addresses[instructions[k][0]] = field + "_test"
            addresses[instructions[j][0]] = field + "_jump"
    if len(addresses) != 20:
        raise ValueError(addresses)
    return addresses


def analyze(script, binary, addresses, data):
    data = Path(data)
    settings = read("perf", "evlist", "-v", "-i", data)
    events = set()
    for line in settings.splitlines():
        if not line.startswith("cpu_core/"):
            continue
        event, detail = line.split(": ", 1)
        period = int(re.search(r",period=(\d+)/", event)[1])
        if int(re.search(r"sample_freq \}: (\d+)", detail)[1]) != period:
            raise ValueError(line)
        if event.endswith("/upp") and "precise_ip: 2" not in line:
            raise ValueError(line)
        events.add(event)
    base = ("perf", "script", "-i", data, "--no-inline", "--ns")
    trace = read(*base, "-F", "tid,time,event,ip,sym,dso")
    ips = read(*base, "--hide-call-graph", "-F", "tid,time,event,ip").splitlines()
    rows = trace.strip().split("\n\n")
    sys.argv = [script, str(data), binary, "--top", "1"]
    with redirect_stdout(io.StringIO()):
        report = runpy.run_path(script)
    if (not report["offset"] or not report["keys"] or report["proc"].returncode or
            report["res"].returncode or len(report["keys"]) != len(report["stacks"])):
        raise ValueError(data)
    observed = defaultdict(Counter)
    for row, entry, stack, names in zip(rows, ips, report["samples"], report["allusers"], strict=True):
        tid, timestamp, token, address = row.split(None, 4)[:4]
        etid, etime, etoken, ip = entry.split()
        if (tid, timestamp, token) != (etid, etime, etoken):
            raise ValueError((entry, row[:128]))
        event = token.removesuffix(":")
        if int(address, 16) != stack[0][0] or event not in events:
            raise ValueError((row[:128], stack[0]))
        c = observed[event]
        c["total"] += 1
        if not any(re.search(r"::(search_iteration|search_root|negamax|quiesce)$", s) for s in names):
            continue
        c["search"] += 1
        # For precise events use sample IP. A call-chain head can point to a successor.
        precise = event.endswith("/upp")
        if precise:
            pc = int(ip, 16)
            if not pc:
                raise ValueError(entry)
            c["head_differs"] += pc != stack[0][0]
        else:
            pc = stack[0][0]
            c["unpack"] += names[0] == "tt::unpack_critical"
        site = addresses.get(pc - report["offset"])
        if site is not None:
            c[site] += 1
            if not precise and site == "after_load" and names[0] != "tt::unpack_critical":
                raise ValueError(names)
    if observed.keys() != events:
        raise ValueError((observed.keys(), events))
    for event, counts in sorted(observed.items()):
        print(data.name, event, dict(counts))


if __name__ == "__main__":
    script, binary, *paths = sys.argv[1:]
    addresses = sites(binary)
    print({hex(k): v for k, v in addresses.items()})
    for path in paths:
        analyze(script, binary, addresses, path)
