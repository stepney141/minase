"""USI benchのプロセス起動と、共通の出力書式。"""

import re
import subprocess

PREFIX = "info string "
END = PREFIX + "end"


def run_usi(binary, commands, *, args=(), cwd=None, cpu=None):
    command = [str(binary), "--protocol", "usi", *args]
    if cpu is not None:
        if type(cpu) is not int or cpu < 0:
            raise ValueError("CPU must be a nonnegative integer")
        command[:0] = ["taskset", "-c", str(cpu)]
    return subprocess.run(
        command,
        input="\n".join((*commands, "quit", "")), cwd=cwd,
        check=True, capture_output=True, text=True,
    ).stdout


def run_alpha_bench(binary, depth, threads, repetitions, eval_file, *, hash_mb=None, cwd=None, cpu=None):
    commands = ["setoption name RuleSet value JCSA", f"setoption name EvalFile value {eval_file}"]
    if hash_mb is not None:
        commands.append(f"setoption name USI_Hash value {hash_mb}")
    commands.extend(("isready", f"bench depth {depth} threads {threads} repetitions {repetitions}"))
    return run_usi(binary, commands, cwd=cwd, cpu=cpu)


def diagnostic_line(line):
    return line.removeprefix(PREFIX)


def position_fields(line, *, strict):
    if not line.startswith("position="):
        return None
    try:
        fields = key_value_fields(line)
    except ValueError:
        if strict:
            raise
        return None
    if not strict:
        # The speed tool retains its original fixed format, including old rows without a score.
        if (tuple(fields) not in (("position", "depth", "nodes", "elapsed"),
                                  ("position", "depth", "nodes", "best", "score", "elapsed"))
                or line != " ".join(line.split())
                or not fields["depth"].isdecimal() or not fields["nodes"].isdecimal()
                or ("score" in fields and not re.fullmatch(r"-?\d+", fields["score"]))
                or not re.fullmatch(r"[\d.]+s", fields["elapsed"])):
            return None
        return fields
    if missing := {"position", "depth", "nodes", "best", "score", "elapsed"} - fields.keys():
        raise ValueError(f"position is missing fields: {', '.join(sorted(missing))}")
    if not (re.fullmatch(r"[0-9]+", fields["depth"])
            and re.fullmatch(r"[0-9]+", fields["nodes"])
            and re.fullmatch(r"-?[0-9]+", fields["score"])
            and re.fullmatch(r"[0-9]+(?:\.[0-9]+)?s", fields["elapsed"])):
        raise ValueError(f"invalid alpha-beta position fields: {line}")
    return fields


def key_value_fields(line):
    fields = {}
    for token in line.split():
        key, sep, value = token.partition("=")
        if not sep or not key or not value or key in fields:
            raise ValueError(f"invalid or duplicate key=value field: {token}")
        fields[key] = value
    return fields
