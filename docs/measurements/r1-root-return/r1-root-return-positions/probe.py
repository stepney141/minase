"""Search the same position with and without the opening history in fresh USI processes."""

import json
import runpy
import sys
from contextlib import contextmanager
from pathlib import Path
from subprocess import PIPE, Popen, TimeoutExpired

NETWORK = "d7a1edb63e8acab062eb24cc52fb137a610ffc8a94243c7a75f42c89e13f5451"
OPENING = "10l11k 6c5e 5j4k 5e3e 3i3h 3a2b 8i8h 3e5f 8l9k 5f6g5f"
SFEN = "lfcsgekgs1fl/a1b1txot1bca/mvrhdq1dhrvm/pppppppppppp/3i4i3/7n4/12/3IP3IP2/PPPP1PPPP1PP/MVRHDNQ1HRVM/ACBGTOXTDB1A/LF1S1KEGSCFL b - 11 -"
RULES = "L1,L2,P0,P3,R1,E1,E3"


@contextmanager
def engine(api, program, network):
    assert network.stem == NETWORK
    with Popen([program, "--protocol", "usi"], stdin=PIPE, stdout=PIPE, text=True) as proc:
        try:
            api["setup"](proc, network, 99999, size=256)
            yield proc
        finally:
            if proc.poll() is None:
                api["send"](proc, "quit")
            try:
                rc = proc.wait(timeout=15)
            except TimeoutExpired:
                proc.kill()
                raise
            if rc:
                raise ValueError(program)


def result(lines, limit):
    best = lines[-1].split()
    assert best[0] == "bestmove" and (len(best) == 2 or len(best) == 4 and best[2] == "ponder")
    infos = [s.split() for s in lines if s.startswith("info depth ")]
    if not infos:
        assert lines == ["info string stop nodes", "bestmove " + best[1]]
        return None
    last = infos[-1]
    assert last[3] == "score" and last[4] in {"cp", "mate"}
    score = int(last[5])
    if last[4] == "mate":
        # USI distinguishes an immediate win (+0) from an immediate loss (-0).
        assert score or last[5] in ("+0", "-0")
        score = last[5]
    pv = last[last.index("pv") + 1 :]
    assert best[1] == pv[0]
    if len(best) == 4:
        assert best[3] == pv[1]
    nodes = int(last[last.index("nodes") + 1])
    assert 0 < nodes <= limit
    return {
        "move": best[1],
        "unit": last[4],
        "score": score,
        "depth": int(last[2]),
        "pv": " ".join(pv),
        "nodes": nodes,
    }


def query(api, program, network, position, limit):
    with engine(api, program, network) as p:
        api["send"](p, "position " + position, "state", "moves", "go nodes " + str(limit))
        state, legal, *out = api["read"](p, "bestmove ")
        assert state.startswith("state rules " + RULES + " board ")
        assert state.endswith(" status ongoing") and legal.startswith("moves ")
        data = result(out, limit)
        assert data is not None and data["move"] in legal.split()[1:]
        return data, state


def example(api, program, network):
    records = []
    for limit in (20000, 80000, 320000):
        full, state = query(api, program, network, "startpos moves " + OPENING, limit)
        bare, same = query(api, program, network, "sfen " + SFEN, limit)
        assert state == same
        records.append({"limit": limit, "full": full, "bare": bare})
    return records


if __name__ == "__main__":
    module, binary, network = map(Path, sys.argv[1:])
    print(json.dumps(example(runpy.run_path(str(module)), binary, network)))
