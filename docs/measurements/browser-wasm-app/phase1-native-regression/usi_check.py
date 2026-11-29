"""Compare bestmove counts of two minase binaries for go/stop/ponderhit/quit scenarios."""
import subprocess, sys, threading, time, queue

NET = "/home/stepney141/board-games/minase/data/browser-wasm-app/a.nnue"


def run(binary, threads, scenario):
    p = subprocess.Popen([binary, "--protocol", "usi"], stdin=subprocess.PIPE, stdout=subprocess.PIPE,
                         stderr=subprocess.DEVNULL, text=True, bufsize=1)
    q = queue.Queue()
    threading.Thread(target=lambda: [q.put(l.strip()) for l in p.stdout] and q.put(None), daemon=True).start()

    def send(s):
        p.stdin.write(s + "\n"); p.stdin.flush()

    def wait_for(prefix, timeout=30):
        end = time.time() + timeout
        lines = []
        while time.time() < end:
            try:
                l = q.get(timeout=end - time.time())
            except queue.Empty:
                break
            if l is None:
                break
            lines.append(l)
            if l.startswith(prefix):
                return lines
        raise RuntimeError(f"no {prefix}: {lines[-3:]}")

    def drain(seconds):
        end = time.time() + seconds
        lines = []
        while time.time() < end:
            try:
                l = q.get(timeout=max(0.01, end - time.time()))
            except queue.Empty:
                break
            if l is None:
                break
            lines.append(l)
        return lines

    send("usi"); wait_for("usiok")
    send("setoption name RuleSet value L0,P0,R1,E0")
    send(f"setoption name EvalFile value {NET}")
    send(f"setoption name Threads value {threads}")
    send("setoption name USI_Hash value 16")
    send("isready"); wait_for("readyok")
    send("usinewgame"); send("position startpos")
    out = []
    if scenario == "natural":
        send("go btime 1000 wtime 1000 byoyomi 200"); out = wait_for("bestmove") + drain(1.5)
    elif scenario == "go-stop":
        send("go btime 600000 wtime 600000"); time.sleep(0.3); send("stop"); out = wait_for("bestmove") + drain(1.5)
    elif scenario == "infinite-stop":
        send("go infinite"); time.sleep(0.3); send("stop"); out = wait_for("bestmove") + drain(1.5)
    elif scenario == "ponder-hit":
        send("go ponder btime 0 wtime 0 byoyomi 1000"); time.sleep(0.3); send("ponderhit"); out = wait_for("bestmove") + drain(1.5)
    elif scenario == "quit":
        send("go infinite"); time.sleep(0.3); send("quit")
        out = drain(3)
        code = p.wait(timeout=10)
        return sum(l.startswith("bestmove") for l in out), code
    errors = [l for l in out if "error" in l]
    send("quit"); code = p.wait(timeout=10)
    return sum(l.startswith("bestmove") for l in out), code, errors


for threads in (1, 2):
    for scenario in ("natural", "go-stop", "infinite-stop", "ponder-hit", "quit"):
        results = [run(b, threads, scenario) for b in sys.argv[1:3]]
        print(f"Threads={threads} {scenario:14s} base={results[0]} candidate={results[1]}",
              "SAME" if results[0] == results[1] else "DIFF")
