"""Compare time since go and time since usinewgame for the same first search."""
from hashlib import sha256
import json
from pathlib import Path
import signal
from statistics import median
from subprocess import PIPE, Popen
import sys
from time import monotonic_ns

MATCH = Path("data/matches/direct-screlu-after-shortest-scaling-vs-master-ltc")
MANIFEST = "66e32f8a8e07962683c6d38eed3dd6040a761dfb72da0d1dbed57ecc583965af"
OPENINGS = "7840b552571ff7fcb75c3b767a8c5911565a9519f2dd34fca380d78ed0043e5d"


def require(ok, detail):
    if not ok:
        raise ValueError(detail)


def trial(binary, net, digest, prefix, wait):
    with Popen([binary, "--protocol", "usi"], stdin=PIPE, stdout=PIPE, text=True) as p:
        def send(line):
            print(line, file=p.stdin, flush=True)

        def receive():
            line = p.stdout.readline().strip()
            require(line and not line.startswith("info string error"), line)
            return line

        def ready():
            send("isready")
            require(receive() == "info string network_sha256 " + digest, digest)
            require(receive() == "readyok", "readyok")

        try:
            signal.alarm(20)
            send("usi")
            line = receive()
            while line != "usiok":
                require(line.startswith(("id ", "option ")), line)
                line = receive()
            send("setoption name RuleSet value lishogi")
            send("setoption name USI_Hash value 256")
            send("setoption name ResignValue value 99999")
            send("setoption name EvalFile value " + net)
            ready()
            position = "position startpos moves " + " ".join(prefix)
            start = monotonic_ns()
            send("usinewgame")
            if wait:
                ready()
            positioned = monotonic_ns()
            send(position)
            go = monotonic_ns()
            send("go nodes 20000")
            line = receive()
            info = []
            while line.startswith("info depth "):
                info.append(line.split())
                line = receive()
            require(line == "info string stop nodes", line)
            result = receive()
            end = monotonic_ns()
            require(result.startswith("bestmove "), result)
            send("moves")
            legal = receive().split()
            require(legal[0] == "moves" and result.split()[1] in legal[1:], result)
            send("quit")
            require(p.wait(timeout=5) == 0, "engine exit")
        finally:
            if p.poll() is None:
                p.kill()
            signal.alarm(0)
    last = info[-1]
    pv = last.index("pv")
    return dict(wait=wait, until_position_ns=positioned-start, until_go_ns=go-start,
                response_ns=end-go, total_ns=end-start, completed_ms=int(last[last.index("time")+1]),
                depth=int(last[2]), nodes=int(last[last.index("nodes")+1]),
                score=last[last.index("score")+1:last.index("nodes")], pv=last[pv+1:], result=result)


def plan():
    for n in range(32):
        for j in range(2):
            who = ("candidate", "baseline")[(n + j) % 2]
            first = bool((n // 2 + j) % 2)
            yield n + 1, who, (first, not first)


def run():
    raw = (MATCH / "manifest.json").read_bytes()
    require(sha256(raw).hexdigest() == MANIFEST, "manifest")
    manifest = json.loads(raw)
    engines = {}
    for who in ("candidate", "baseline"):
        player = manifest[who]
        ident = player["identity"]
        binary = Path("target/match-cache") / ident["hash"] / "minase"
        ((option, net),) = player["options"]
        require(option == "EvalFile" and sha256(binary.read_bytes()).hexdigest() == ident["sha256"], who)
        engines[who] = (binary, net, player["network_sha256"])
    moves = []
    for n in range(1, 33):
        pair = json.loads((MATCH / "pairs" / f"{n:020}.json").read_text())
        require(pair["pair_number"] == n, n)
        moves.append(pair["opening"]["moves"])
    require(sha256(json.dumps(moves).encode()).hexdigest() == OPENINGS, "opening order")
    return [dict(pair=n, player=who, **trial(*engines[who], moves[n-1], wait))
            for n, who, order in plan() for wait in order]


def summarize(rows):
    groups = {"candidate": [], "baseline": []}
    require(len(rows) == 128, "record count")
    for i, (n, who, order) in enumerate(plan()):
        pair = rows[2*i:2*i+2]
        for row, wait in zip(pair, order, strict=True):
            require((row["pair"], row["player"], row["wait"]) == (n, who, wait), i)
            require(0 < row["until_position_ns"] < row["until_go_ns"], i)
            require(row["total_ns"] == row["until_go_ns"] + row["response_ns"], i)
            require(row["response_ns"] >= row["completed_ms"] * 1_000_000 >= 0, i)
            require(0 < row["nodes"] <= 20000 and row["depth"] > 0, i)
        for k in ("depth", "nodes", "score", "pv", "result"):
            require(pair[0][k] == pair[1][k], (i, k))
        groups[who].append(sorted(pair, key=lambda r: r["wait"]))
    for who, pairs in groups.items():
        def ms(r, key):
            if key == "gap":
                return r["response_ns"] / 1e6 - r["completed_ms"]
            return r[key] / 1e6

        for key in ("until_position_ns", "response_ns", "gap", "total_ns"):
            a, b = zip(*[(ms(x, key), ms(y, key)) for x, y in pairs], strict=True)
            diff = [y-x for x, y in zip(a, b, strict=True)]
            print(who, key, *(f"{median(v):.3f}" for v in (a, b, diff)), sum(d < 0 for d in diff))


def timeout(*_):
    raise TimeoutError("no timely engine response")


if __name__ == "__main__":
    _, action, name = sys.argv
    if action == "run":
        signal.signal(signal.SIGALRM, timeout)
        data = run()
        with Path(name).open("x") as stream:
            json.dump(data, stream, indent=2)
            stream.write("\n")
    elif action == "read":
        data = json.loads(Path(name).read_text())
    else:
        raise ValueError(action)
    summarize(data)
