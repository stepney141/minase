"""Run the fixed Python mutations one at a time on a copy of the pinned source."""

import argparse
import csv
from collections import namedtuple
from difflib import unified_diff
from pathlib import Path
import re
import shlex
import shutil
import subprocess
import sys
import tempfile

HERE = Path(__file__).resolve().parent
ROOT = HERE.parents[3]
SOURCE = HERE / "source"
PHASE5 = HERE
PHASE0 = ROOT / "docs/measurements/test-granularity-fixes/test-granularity-fixes-phase0/python"
COMMIT = "6fc879561133aad616128ef226afe5749b2b34a8"
ZERO = Path("tools/train/zero")
MEASURE = Path("docs/measurements/alphazero-inference-transfer")
COMMON = Path("scripts/vast/common")

sys.path[:0] = [str(PHASE5), str(PHASE0)]
from after_cases import ADAPTATIONS, OWNERS
from cases import CASES as GC_CASES
from review_cases import CASES as EXTRA_CASES
from z_cases import CASES as Z_CASES

Fixed = namedtuple("Fixed", "id group path description owners old new resources")


def all_cases():
    fixed = []
    for case in (*GC_CASES, *Z_CASES):
        old, new = ADAPTATIONS.get(case.id, getattr(case, "baseline", None) or (case.old, case.new))
        fixed.append(Fixed(case.id, case.id.split("-")[1][0], case.path, case.description,
                           (OWNERS.get(case.id, case.owner),), old, new, case.resources))
    for case in EXTRA_CASES:
        if case.id.startswith("P5R-B") or case.id == "Z8-B2":
            fixed.append(Fixed(case.id, "追加B", case.path, case.description,
                               tuple(after for _, after in case.owners), case.after_old or case.old, case.new, ""))
    assert len(fixed) == len({case.id for case in fixed}) == 113
    return fixed


def command_for(tree, test):
    if test.startswith("test_measure_generation."):
        python, cwd = "python3", tree / MEASURE
    elif test.startswith("test_common."):
        python, cwd = "python3", tree / COMMON
    else:
        python, cwd = sys.executable, tree / ZERO
    return [python, "-B", "-m", "unittest", "-v", test], cwd


def run_test(tree, test, log):
    args, cwd = command_for(tree, test)
    command = ["nice", "-n", "10", *args]
    with log.open("w", encoding="utf-8") as out:
        print(f"$ (cd {cwd.relative_to(HERE)} && {shlex.join(command)})", file=out, flush=True)
        result = subprocess.run(command, cwd=cwd, stdout=out, stderr=subprocess.STDOUT, check=False)
    text = log.read_text(encoding="utf-8", errors="replace")
    if not re.search(r"(?m)^Ran 1 test in ", text):
        return "unusable", "担当テスト1件の実行を確認できない"
    if result.returncode == 0 and re.search(r"(?m)^OK$", text):
        return "pass", "-"
    name = test.rsplit(".", 1)[1]
    named = rf"(?m)^(?:FAIL|ERROR): {re.escape(name)} \({re.escape(test)}\)(?:\s|$)"
    invalid = (r"(?m)^(?:SyntaxError|IndentationError|TabError):|_FailedTest|TimeoutExpired|"
               r"BackendCompilerFailed|InternalTorchDynamoError|CppCompileError|CalledProcessError:.*(gcc|g\+\+|clang)")
    if result.returncode == 1 and re.search(named, text) and not re.search(invalid, text):
        return "fail", "-"
    return "unusable", "担当テストの失敗として扱えない終了"


def patch_command(path):
    return ["patch", "--force", "--fuzz=0", "--no-backup-if-mismatch", "-p1", "-i", str(path)]


def prepare_patch(tree, case):
    prior = PHASE5 / "patches" / (case.id + ".patch")
    output = HERE / "patches" / prior.name
    dry = subprocess.run([*patch_command(prior), "--dry-run"], cwd=tree, capture_output=True, text=True, check=False)
    if dry.returncode == 0:
        shutil.copyfile(prior, output)
        return output, "reused", "-"
    original = (tree / case.path).read_text()
    if original.count(case.old) != 1:
        return None, "unavailable", f"差分を適用できず、同じ置き換えの箇所も{original.count(case.old)}件"
    altered = original.replace(case.old, case.new, 1)
    diff = "".join(unified_diff(original.splitlines(True), altered.splitlines(True),
                                 fromfile=f"a/{case.path}", tofile=f"b/{case.path}"))
    output.write_text(f"diff --git a/{case.path} b/{case.path}\n" + diff, encoding="utf-8")
    return output, "rebuilt", "-"


def verify(cases):
    if (HERE / "source-commit.txt").read_text().strip() != COMMIT:
        raise RuntimeError("source copy does not identify the requested commit")
    logs = HERE / "logs"
    logs.mkdir(exist_ok=True)
    (HERE / "patches").mkdir(exist_ok=True)
    verdicts = HERE / "verdicts-final.tsv"
    result = True
    controls = {}
    with (tempfile.TemporaryDirectory(prefix="mutations-", dir=HERE) as temporary,
          verdicts.open("a", newline="", encoding="utf-8") as stream):
        tree = Path(temporary) / "source"
        shutil.copytree(SOURCE, tree, symlinks=True)
        fields = ("id", "group", "test", "without_mutation", "result", "patch", "reason")
        writer = csv.DictWriter(stream, fields, delimiter="\t", lineterminator="\n")
        if stream.tell() == 0:
            writer.writeheader()
        for case in cases:
            for test in case.owners:
                if test not in controls:
                    control = logs / ("control-" + test + ".log")
                    controls[test] = run_test(tree, test, control)
            patch, patch_origin, issue = prepare_patch(tree, case)
            outcomes = []
            if patch is None:
                outcomes = [(test, "unavailable", issue) for test in case.owners]
            else:
                command = patch_command(patch)
                subprocess.run(command, cwd=tree, check=True, stdout=subprocess.DEVNULL)
                source = tree / case.path
                try:
                    try:
                        compile(source.read_bytes(), case.path, "exec")
                    except SyntaxError as error:
                        outcomes = [(test, "unavailable", f"コンパイル失敗: {error.msg}") for test in case.owners]
                    else:
                        for index, test in enumerate(case.owners, 1):
                            outcome, reason = run_test(tree, test, logs / f"{case.id}-{index}.log")
                            clean, _ = controls[test]
                            if clean != "pass":
                                outcomes.append((test, "unavailable", "未変異の担当テストが通らない"))
                            elif outcome == "unusable":
                                outcomes.append((test, "unavailable", reason))
                            else:
                                outcomes.append((test, "detected" if outcome == "fail" else "survived", reason))
                finally:
                    subprocess.run([*command, "-R"], cwd=tree, check=True, stdout=subprocess.DEVNULL)
                    subprocess.run(["git", "diff", "--no-index", "--exit-code", "--", str(SOURCE / case.path), str(source)],
                                   cwd=ROOT, check=True)
            for test, status, reason in outcomes:
                print(case.id, status, test, reason, flush=True)
                writer.writerow(dict(zip(fields, (case.id, case.group, test, controls[test][0], status, patch_origin, reason))))
                result &= status == "detected"
            stream.flush()
    return result


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("ids", nargs="*")
    args = parser.parse_args()
    cases = all_cases()
    if set(args.ids) - {case.id for case in cases}:
        parser.error("unknown mutation ID")
    return int(not verify([case for case in cases if not args.ids or case.id in args.ids]))


if __name__ == "__main__":
    raise SystemExit(main())
