"""親比較で、片側ずつbenchの出力を検査し、比較する欄を残す。"""

from dataclasses import dataclass
from itertools import zip_longest
import re

from bench_usi import END, PREFIX, diagnostic_line, key_value_fields, position_fields

ALPHA_EXCLUDED = {"position": {"elapsed"}, "summary": {"elapsed", "nps"}}
MCTS_EXCLUDED = re.compile(r" (?:elapsed-ms|sps|tree-bytes) [0-9]+(?= |$)")


@dataclass(frozen=True)
class BenchOutput:
    lines: tuple[str, ...]
    network: str | None = None


def diagnostic_lines(output):
    lines = output.splitlines()
    for line in lines:
        if line.startswith(PREFIX + "error:"):
            raise ValueError(f"engine reported {diagnostic_line(line)}")
    if not lines or lines[-1] != END or lines.count(END) != 1:
        raise ValueError("expected exactly one end line at the end of bench output")
    return lines[:-1]


def alpha_row(fields, kind):
    return " ".join(f"{key}={value}" for key, value in sorted(fields.items()) if key not in ALPHA_EXCLUDED[kind])


def unsigned(fields, key, where):
    value = fields.get(key, "")
    if not re.fullmatch(r"[0-9]+", value):
        raise ValueError(f"{where}: expected an unsigned integer for {key}")
    return int(value)


def validate_alpha(output, expected_sha):
    lines = diagnostic_lines(output)
    if lines.count("readyok") != 1:
        raise ValueError("expected one readyok from alpha-beta bench preparation")
    network_lines = [line for line in lines if line.startswith(PREFIX + "network_sha256 ")]
    if network_lines != [f"{PREFIX}network_sha256 {expected_sha}"]:
        raise ValueError("reported network SHA-256 does not match the commit's fixed network")

    ready = lines.index("readyok")
    positions, nodes, summary, normalized = set(), 0, None, []
    for index, raw in enumerate(lines):
        if raw == "readyok" or raw == network_lines[0]:
            continue
        if not raw.startswith(PREFIX):
            raise ValueError(f"expected a USI diagnostic line: {raw}")
        line = diagnostic_line(raw)
        if line.startswith("position="):
            if summary is not None or index < ready:
                raise ValueError("position outside the alpha-beta bench body")
            fields = position_fields(line, strict=True)
            if fields["position"] in positions:
                raise ValueError(f"duplicate position: {fields['position']}")
            positions.add(fields["position"])
            nodes += unsigned(fields, "nodes", "position")
            normalized.append("position " + alpha_row(fields, "position"))
        elif line.startswith("summary:"):
            if summary is not None or index < ready:
                raise ValueError("expected one alpha-beta summary after the position lines")
            summary = key_value_fields(line.removeprefix("summary:"))
            unsigned(summary, "depth", "summary")
            unsigned(summary, "nps", "summary")
            if not re.fullmatch(r"[0-9]+(?:\.[0-9]+)?s", summary.get("elapsed", "")):
                raise ValueError("summary: expected elapsed time")
            normalized.append("summary " + alpha_row(summary, "summary"))
        elif not line.startswith("accumulators:"):
            normalized.append(line)
    if not positions:
        raise ValueError("alpha-beta bench contains no position lines")
    if summary is None:
        raise ValueError("alpha-beta bench contains no summary")
    if (unsigned(summary, "positions", "summary") != len(positions)
            or unsigned(summary, "nodes", "summary") != nodes):
        raise ValueError("alpha-beta summary does not match the position count and node total")
    return BenchOutput(tuple(normalized), expected_sha)


def space_fields(text, required, where):
    tokens = text.split()
    fields = dict(zip(tokens[::2], tokens[1::2]))
    if len(tokens) != 2 * len(fields) or not required <= fields.keys():
        raise ValueError(f"{where}: missing or malformed fields")
    return fields


def stats_fields(text, required, where):
    fields, marker, result = text.partition(" result ")
    if not marker or not result.strip():
        raise ValueError(f"{where}: missing result")
    # Proven results can include distance and flags after the result value.
    return space_fields(fields, required, where)


def validate_mcts(output):
    raw = diagnostic_lines(output)
    if any(not line.startswith(PREFIX) for line in raw):
        raise ValueError("expected USI diagnostic lines for PV-MCTS bench")
    lines = [diagnostic_line(line) for line in raw]
    if len(lines) < 2 or not lines[0].startswith("bench mcts ") or not lines[-1].startswith("summary "):
        raise ValueError("PV-MCTS bench needs a header and a final summary")
    space_fields(lines[0].removeprefix("bench mcts "), {"nodes", "batch"}, "PV-MCTS header")
    summary = space_fields(lines[-1].removeprefix("summary "), {"simulations", "elapsed-ms", "sps"}, "PV-MCTS summary")
    unsigned(summary, "elapsed-ms", "PV-MCTS summary")
    unsigned(summary, "sps", "PV-MCTS summary")
    positions, simulations = set(), 0
    current, candidates = None, set()
    for line in lines[1:-1]:
        if line.startswith("position "):
            if current is not None and not candidates:
                raise ValueError(f"{current}: expected a root and at least one candidate")
            match = re.fullmatch(r"position (\S+) best \S+ stop \S+ pv(?: .+)?", line)
            if not match:
                raise ValueError(f"malformed PV-MCTS position: {line}")
            current = match[1]
            if current in positions:
                raise ValueError(f"duplicate position: {current}")
            positions.add(current)
            root_seen = False
            candidates = set()
        elif line.startswith("movestats root ") and current is not None and not root_seen:
            root = stats_fields(line.removeprefix("movestats root "),
                                {"simulations", "reused", "visits", "value", "tree-bytes", "capacity-bytes",
                                 "elapsed-ms", "soft-ms", "hard-ms"}, "PV-MCTS root")
            simulations += unsigned(root, "simulations", "PV-MCTS root")
            unsigned(root, "tree-bytes", "PV-MCTS root")
            unsigned(root, "elapsed-ms", "PV-MCTS root")
            root_seen = True
        elif line.startswith("movestats move ") and current is not None and root_seen:
            move, _, text = line.removeprefix("movestats move ").partition(" ")
            stats_fields(text, {"visits", "value-sum", "q", "prior", "value"}, "PV-MCTS candidate")
            if not move or move in candidates:
                raise ValueError(f"{current}: missing or duplicate candidate move: {move!r}")
            candidates.add(move)
        else:
            raise ValueError(f"unexpected PV-MCTS bench line: {line}")
    if not positions:
        raise ValueError("PV-MCTS bench contains no position lines")
    if not candidates:
        raise ValueError(f"{current}: expected a root and at least one candidate")
    if unsigned(summary, "simulations", "PV-MCTS summary") != simulations:
        raise ValueError("PV-MCTS summary does not match the simulation total")
    return BenchOutput(tuple(MCTS_EXCLUDED.sub("", line) for line in lines))


def compare_outputs(first, second):
    if first.network != second.network:
        raise ValueError(f"network SHA-256 differs: {first.network} != {second.network}")
    for row, (before, after) in enumerate(zip_longest(first.lines, second.lines), 1):
        if before != after:
            raise ValueError(f"output differs at comparison line {row}:\n  before: {before}\n  after:  {after}")