#!/usr/bin/env python3
"""探索結果の親比較の判断を、小さな履歴と出力で検査する。"""

from contextlib import redirect_stdout
import hashlib
import io
import os
from pathlib import Path
import subprocess
import sys
import tempfile
import unittest
from unittest.mock import patch

from bench_ci_range import select_range
from bench_usi import run_usi
from bench_validation import compare_outputs, validate_alpha, validate_mcts
from check_bench_unchanged import Commit, Group, build_inputs, check_groups, choose_groups, git, read_history


def oid(label):
    return f"{ord(label):040x}"


def commit(label, parents, message="refactor: preserve search"):
    return Commit(oid(label), tuple(map(oid, parents)), message)


def revert(label):
    return f"revert: undo earlier change\n\nThis reverts commit {oid(label)}."


def correction(label):
    return f"chore: correct declaration\n\nChanges-search-results: {oid(label)}"


class HistoryTests(unittest.TestCase):
    def check_history(self, commits, start, expected, *, policy="P"):
        groups, messages = choose_groups(commits, set(map(oid, start)), oid(policy))
        labels = {row.oid: chr(int(row.oid, 16)) for row in commits}
        actual = {("".join(labels[a] for a in group.starts), "".join(labels[b] for b in group.ends)): {
            labels[a] + labels[b] for a, b in group.edges
        } for group in groups}
        self.assertEqual(actual, expected)
        return messages

    def assert_diagnostic(self, messages, label, *fragments):
        matching = [message for message in messages if oid(label) in message]
        self.assertEqual(len(matching), 1, messages)
        for fragment in fragments:
            self.assertIn(fragment, matching[0])

    def test_linear_invariant_and_change_boundary(self):
        history = [commit("O", ""), commit("P", "O"), commit("A", "P", "refactor(search)!: move code"),
                   commit("B", "A", "docs: explain bench")]
        self.check_history(history, "OP", {("P", "B"): {"PA", "AB"}})
        history += [commit("C", "B", "feat!: change search"), commit("D", "C", "perf: speed up search")]
        self.check_history(history, "OP", {("P", "B"): {"PA", "AB"}, ("C", "D"): {"CD"}})

    def test_merge_with_invariant_or_changing_branch(self):
        base = [commit("O", ""), commit("P", "O"), commit("X", "P")]
        merge = commit("M", "XA", "Merge branch")
        self.check_history([*base, commit("A", "P"), merge], "OPX",
                           {("PX", "M"): {"PA", "AM", "XM"}})
        self.check_history([*base, commit("A", "P", "fix: change search"), commit("B", "A"),
                            commit("M", "XB", "Merge branch")], "OPX", {("A", "M"): {"AB", "BM"}})

    def test_merge_after_branch_already_absorbed_master(self):
        self.check_history([commit("O", ""), commit("P", "O"), commit("X", "P"),
                            commit("B", "P", "feat: change search"), commit("I", "BX", "Merge master"),
                            commit("M", "XI", "Merge branch")], "OPX", {("B", "M"): {"BI", "IM"}})

    def test_both_sides_changing_and_independent_merges(self):
        common = [commit("O", ""), commit("P", "O"), commit("A", "P", "feat: change search A"),
                  commit("B", "P", "fix: change search B"), commit("C", "AB", "Merge B")]
        messages = self.check_history(common, "OPA", {("B", "B"): set(), ("C", "C"): set()})
        self.assertEqual(len(messages), 1, messages)
        self.assert_diagnostic(messages, "C", "no match", "parent")
        self.check_history([*common, commit("D", "BA", "Merge A"), commit("E", "CD", "Merge D")],
                           "OPABC", {("D", "D"): set(), ("E", "E"): set()})

    def test_start_need_not_be_ancestor_and_target_can_be_empty(self):
        history = [commit("O", ""), commit("P", "O"), commit("B", "P")]
        self.check_history(history, "OPA", {("P", "B"): {"PB"}})
        self.check_history(history, "OPBA", {})

    def test_revert_inherits_unchanged_or_changed(self):
        self.check_history([commit("O", ""), commit("P", "O"), commit("A", "P"), commit("B", "A", revert("A")),
                            commit("C", "B", "feat: change search"), commit("D", "C", revert("C")),
                            commit("E", "D")], "OP", {("P", "B"): {"PA", "AB"}, ("C", "C"): set(), ("D", "E"): {"DE"}})

    def test_revert_inherits_correction_from_later_commit(self):
        self.check_history([commit("O", ""), commit("P", "O"), commit("A", "P"), commit("B", "A", revert("A")),
                            commit("C", "B", correction("A"))], "OP", {("A", "A"): set(), ("B", "C"): {"BC"}})

    def test_correction_outside_range_changes_merge_classification(self):
        self.check_history([commit("O", ""), commit("P", "O"), commit("A", "P"), commit("B", "A", correction("A")),
                            commit("C", "P", "feat: change search"), commit("M", "BC", "Merge C")], "OPAB",
                           {("C", "C"): set(), ("M", "M"): set()})

    def test_invalid_declarations_outside_range_are_reported_and_ignored(self):
        messages = self.check_history([commit("O", ""), commit("P", "O"), commit("A", "P", "Legacy subject"),
                                       commit("B", "A", correction("Z")), commit("C", "B")], "OPAB",
                                      {("B", "C"): {"BC"}})
        self.assertEqual(len(messages), 2)
        self.assert_diagnostic(messages, "A", "subject", "changes", "outside range")
        self.assert_diagnostic(messages, "B", "correction", "ignor", "outside range")

    def test_legacy_revert_without_target_and_revert_of_it(self):
        messages = self.check_history([commit("O", ""), commit("A", "O", "revert: legacy undo"),
                                       commit("P", "A"), commit("B", "P", revert("A"))], "O",
                                      {("A", "P"): {"AP"}, ("B", "B"): set()})
        self.assert_diagnostic(messages, "A", "revert target", "changes", "before policy start")

    def test_policy_does_not_apply_to_branch_forked_before_start(self):
        messages = self.check_history([commit("O", ""), commit("P", "O"), commit("A", "O", correction("Z")),
                                       commit("M", "PA", "Merge A")], "OP", {("OP", "M"): {"OA", "AM", "PM"}})
        self.assert_diagnostic(messages, "A", "correction", "ignor", "before policy start")

    def test_malformed_target_declarations_after_policy_start_fail(self):
        for message, error in (("Revert legacy change", "invalid commit subject"),
                               ("perf(search):", "invalid commit subject"),
                               ("revert: missing hash", "invalid revert target"),
                               (revert("Z"), "invalid revert target"),
                               (revert("P") + f"\nThis reverts commit {oid('O')}.", "invalid revert target"),
                               (correction("Z"), "invalid correction"),
                               (correction("A"), "invalid correction"),
                               ("chore: correction\n\nChanges-search-results: abc123", "invalid correction")):
            with self.subTest(message=message), self.assertRaisesRegex(ValueError, error):
                choose_groups([commit("O", ""), commit("P", "O"), commit("A", "P", message)], {oid("O"), oid("P")}, oid("P"))

    def test_correction_cannot_name_a_sibling_commit(self):
        history = [commit("O", ""), commit("P", "O"), commit("B", "P"),
                   commit("A", "P", correction("B")), commit("M", "AB", "Merge B")]
        with self.assertRaisesRegex(ValueError, "invalid correction"):
            choose_groups(history, {oid("O"), oid("P")}, oid("P"))

    def test_cannot_correct_a_revert_kind(self):
        history = [commit("O", ""), commit("P", "O"), commit("A", "P", revert("P")),
                   commit("B", "A", correction("A"))]
        with self.assertRaisesRegex(ValueError, "invalid correction"):
            choose_groups(history, {oid("O"), oid("P")}, oid("P"))

    def test_octopus_and_unrelated_root_fail(self):
        base = [commit("O", ""), commit("P", "O"), commit("A", "P"), commit("B", "P"), commit("C", "P")]
        with self.assertRaisesRegex(ValueError, "3 parents"):
            choose_groups([*base, commit("M", "ABC", "Merge three branches")], {oid("O"), oid("P")}, oid("P"))
        with self.assertRaisesRegex(ValueError, "root commit in target"):
            choose_groups([commit("A", "")], {oid("O"), oid("P")}, oid("P"))


class EventTests(unittest.TestCase):
    def setUp(self):
        temp = tempfile.TemporaryDirectory()
        self.addCleanup(temp.cleanup)
        self.root = Path(temp.name)
        git(self.root, "init", "--quiet")
        git(self.root, "config", "user.name", "Bench fixture")
        git(self.root, "config", "user.email", "bench@example.test")
        self.tree = subprocess.check_output(["git", "-C", self.root, "mktree"], input="", text=True).strip()
        self.base = self.commit(message="chore: start history")
        self.before = self.commit(self.base)
        self.after = self.commit(self.before)

    def commit(self, *parents, message="refactor: rearrange code"):
        args = [item for parent in parents for item in ("-p", parent)]
        return git(self.root, "commit-tree", self.tree, *args, "-m", message).strip()

    def push(self, sha, **fields):
        event = {"before": self.before, "after": sha, "created": False, "deleted": False,
                 "forced": False, "ref": "refs/heads/master", **fields}
        return select_range(self.root, "push", event, sha)

    def test_regular_push_uses_before_and_checkout(self):
        self.assertEqual(self.push(self.after), (self.before, self.after))

    def test_new_release_uses_unique_master_fork(self):
        release = self.commit(self.before, message="docs: document release")
        git(self.root, "update-ref", "refs/remotes/origin/master", self.after)
        self.assertEqual(self.push(release, before="0" * 40, created=True, ref="refs/heads/release/v1"),
                         (self.before, release))

    def test_new_release_refuses_ambiguous_fork(self):
        other = self.commit(self.before, message="docs: document release")
        master = self.commit(self.after, other, message="Merge release")
        release = self.commit(other, self.after, message="Merge master")
        git(self.root, "update-ref", "refs/remotes/origin/master", master)
        with self.assertRaisesRegex(ValueError, "found 2"):
            self.push(release, before="0" * 40, created=True, ref="refs/heads/release/v1")

    def test_force_push_rewriting_history_fails(self):
        side = self.commit(self.base, message="docs: rewrite branch")
        with self.assertRaisesRegex(ValueError, "push rewrites history"):
            self.push(side, forced=True)
        self.assertEqual(self.push(self.after, forced=True), (self.before, self.after))

    def test_deleted_branch_and_manual_run_skip(self):
        self.assertIsNone(self.push("0" * 40, deleted=True))
        self.assertIsNone(select_range(self.root, "workflow_dispatch", {}, "not-a-commit"))

    def test_pull_request_uses_other_parent_of_checkout(self):
        head = self.commit(self.before, message="docs: explain PR")
        event = {"pull_request": {"head": {"sha": head}}}
        for parents in ((head, self.after), (self.after, head)):
            with self.subTest(parents=parents):
                merge = self.commit(*parents, message="Merge PR")
                self.assertEqual(select_range(self.root, "pull_request", event, merge), (self.after, merge))
        unrelated_merge = self.commit(self.after, self.before, message="Merge without PR head")
        with self.assertRaises(ValueError) as error:
            select_range(self.root, "pull_request", event, unrelated_merge)
        self.assertIn(head, str(error.exception))

    def test_git_history_reader_preserves_parents_and_message_body(self):
        end = self.commit(self.after, message=f"chore: correct earlier declaration\n\nChanges-search-results: {self.before}")
        history = read_history(self.root, end)
        groups, _ = choose_groups(history, {self.base}, self.before)
        self.assertEqual({(group.starts, group.ends) for group in groups}, {((self.before,), (end,))})
        self.assertEqual(set(groups[0].edges), {(self.before, self.after), (self.after, end)})


class BuildInputsTests(unittest.TestCase):
    def test_input_signature_includes_workspace_manifests_but_not_unrelated_manifests(self):
        with tempfile.TemporaryDirectory() as directory:
            root = Path(directory)
            git(root, "init", "--quiet")
            git(root, "config", "user.name", "Bench fixture")
            git(root, "config", "user.email", "bench@example.test")

            def commit_file(name, content):
                path = root / name
                path.parent.mkdir(parents=True, exist_ok=True)
                path.write_text(content, encoding="utf-8")
                git(root, "add", "--", name)
                return git(root, "commit-tree", git(root, "write-tree").strip(), "-m", "chore: set up input").strip()

            commit_file("Cargo.toml", '[workspace]\nmembers = ["crates/minase", "tools/helper"]\n')
            base = commit_file("tools/helper/Cargo.toml", '[package]\nname = "helper"\n')
            docs = commit_file("docs/measurement/Cargo.toml", '[package]\nname = "calibration"\n')
            changed = commit_file("tools/helper/Cargo.toml", '[package]\nname = "new-helper"\n')
            self.assertEqual(build_inputs(root, base), build_inputs(root, docs))
            self.assertNotEqual(build_inputs(root, docs), build_inputs(root, changed))


SHA = "a" * 64
OTHER_SHA = "b" * 64


def alpha_output(*, two_positions=False, sha=SHA):
    rows = ["position=start depth=16 nodes=12 best=7g7f score=-10 elapsed=1.0s"]
    if two_positions:
        rows += ["position=middle depth=15 nodes=8 best=8g8f score=4 elapsed=1.0s"]
    summary = f"summary: positions={len(rows)} depth=16 nodes={20 if two_positions else 12} elapsed=2.0s nps=10"
    info = [f"network_sha256 {sha}", *rows, summary, "accumulators: updates=42", "end"]
    return "\n".join(["readyok", *(f"info string {row}" for row in info), ""])


def mcts_output():
    rows = (
        "bench mcts nodes 1 batch 256 capacity-bytes 1024",
        "position start best 7g7f stop nodes pv 7g7f",
        "movestats root simulations 1 reused 0 visits 0 value 0.5 tree-bytes 32 capacity-bytes 1024 elapsed-ms 5 soft-ms - hard-ms - result none",
        "movestats move 7g7f visits 0 value-sum 0 q - prior 1 value - result none",
        "summary simulations 1 elapsed-ms 5 sps 200",
        "end",
    )
    return "\n".join(f"info string {line}" for line in rows) + "\n"


class OutputTests(unittest.TestCase):
    def test_score_only_difference_fails(self):
        output = alpha_output()
        before = validate_alpha(output, SHA)
        after = validate_alpha(output.replace("score=-10", "score=-11"), SHA)
        with self.assertRaises(ValueError) as error:
            compare_outputs(before, after)
        for score in ("score=-10", "score=-11"):
            self.assertRegex(str(error.exception), rf"{score}\b")
        self.assertIn("start", str(error.exception))

    def test_missing_field_and_wrong_totals_fail(self):
        output = alpha_output()
        with self.assertRaisesRegex(ValueError, "missing fields: best"):
            validate_alpha(output.replace(" best=7g7f", ""), SHA)
        for old, new in (("positions=1", "positions=2"), ("summary: positions=1 depth=16 nodes=12", "summary: positions=1 depth=16 nodes=13")):
            with self.subTest(old=old), self.assertRaisesRegex(ValueError, "summary does not match"):
                validate_alpha(output.replace(old, new), SHA)

    def test_position_order_is_compared(self):
        output = alpha_output(two_positions=True)
        lines = output.splitlines()
        lines[2], lines[3] = lines[3], lines[2]
        before = validate_alpha(output, SHA)
        after = validate_alpha("\n".join(lines), SHA)
        with self.assertRaises(ValueError) as error:
            compare_outputs(before, after)
        self.assertIn("start", str(error.exception))
        self.assertIn("middle", str(error.exception))

    def test_early_end_and_empty_position_set_fail(self):
        lines = alpha_output().splitlines()
        for invalid in (lines[:2] + [lines[-1]] + lines[2:], lines[:2] + [lines[-1]] + lines[2:-1]):
            with self.assertRaisesRegex(ValueError, "exactly one end line at the end"):
                validate_alpha("\n".join(invalid), SHA)
        with self.assertRaisesRegex(ValueError, "no position lines"):
            validate_alpha("\n".join(lines[:2] + lines[3:]), SHA)

    def test_engine_error_invalidates_bench_output_with_or_without_end(self):
        error_line = "info string error: bench unavailable\n"
        for mode, validate, output in (
            ("alpha-beta", lambda text: validate_alpha(text, SHA), alpha_output()),
            ("mcts", validate_mcts, mcts_output()),
        ):
            for case, invalid in (
                ("error only", error_line),
                ("error before end", output.replace("info string end", error_line + "info string end")),
            ):
                with self.subTest(mode=mode, case=case):
                    with self.assertRaises(ValueError) as error:
                        validate(invalid)
                    self.assertIn("bench unavailable", str(error.exception))

    def test_parent_comparison_rejects_engine_error_on_either_or_both_sides(self):
        git_env = {
            **{key: value for key, value in os.environ.items() if not key.startswith("GIT_")},
            "GIT_CONFIG_GLOBAL": os.devnull,
            "GIT_CONFIG_NOSYSTEM": "1",
        }
        with tempfile.TemporaryDirectory() as name, patch.dict(os.environ, git_env, clear=True):
            root = Path(name) / "repo"
            root.mkdir()
            git(root, "init", "--quiet")
            git(root, "config", "user.name", "Bench fixture")
            git(root, "config", "user.email", "bench@example.test")
            (root / "Cargo.toml").write_text('[workspace]\nmembers = ["crates/minase"]\n')
            net = root / "crates/minase/nets/test-layer-stack.bin"
            net.parent.mkdir(parents=True)
            net.write_bytes(b"test net")
            sha = hashlib.sha256(b"test net").hexdigest()
            commits = []
            for contents in ("before", "after"):
                # Distinct inputs prevent the comparator from reusing a build.
                (net.parent / "marker").write_text(contents)
                git(root, "add", "--", "Cargo.toml", "crates")
                tree = git(root, "write-tree").strip()
                parents = ("-p", commits[-1]) if commits else ()
                commits.append(git(root, "commit-tree", tree, *parents, "-m", f"test: {contents}").strip())
            before, after = commits
            group = Group((before,), (after,), ((before, after),))
            original_run = subprocess.run

            for failing in ({before}, {after}, {before, after}):
                with self.subTest(failing=failing), tempfile.TemporaryDirectory(dir=name) as scratch:
                    def run(command, **kwargs):
                        if command[0] in ("git", "tar"):
                            return original_run(command, **kwargs)
                        if command[0] == "nice":
                            return subprocess.CompletedProcess(command, 0)
                        self.assertEqual(Path(command[0]).name, "minase")
                        output = mcts_output() if "--search" in command else alpha_output(sha=sha)
                        if kwargs["cwd"].name in failing:
                            output = output.replace("info string end", "info string error: bench unavailable\ninfo string end")
                        return subprocess.CompletedProcess(command, 0, stdout=output)

                    with patch("subprocess.run", side_effect=run), redirect_stdout(io.StringIO()):
                        with self.assertRaises(ValueError) as error:
                            check_groups(root, Path(scratch), [group])
                    self.assertIn("bench unavailable", str(error.exception))
                    self.assertIn(before if before in failing else after, str(error.exception))

    def test_network_mismatch_on_one_side_and_between_valid_sides(self):
        with self.assertRaisesRegex(ValueError, "does not match the commit's fixed network"):
            validate_alpha(alpha_output(sha=OTHER_SHA), SHA)
        with self.assertRaisesRegex(ValueError, "network SHA-256 differs"):
            compare_outputs(validate_alpha(alpha_output(), SHA), validate_alpha(alpha_output(sha=OTHER_SHA), OTHER_SHA))

    def test_alpha_ignores_only_declared_telemetry(self):
        output = alpha_output()
        before = validate_alpha(output, SHA)
        after = output.replace("elapsed=1.0s", "elapsed=5.0s").replace("elapsed=2.0s nps=10", "elapsed=9.0s nps=3").replace("updates=42", "updates=100")
        compare_outputs(before, validate_alpha(after, SHA))
        with self.assertRaisesRegex(ValueError, "output differs"):
            compare_outputs(before, validate_alpha(after.replace("score=-10", "score=-10 extra=kept"), SHA))

    def test_mcts_checks_root_candidates_summary_and_compares_remaining_fields(self):
        output = mcts_output()
        before = validate_mcts(output)
        after = output.replace("elapsed-ms 5", "elapsed-ms 9").replace("sps 200", "sps 100").replace("tree-bytes 32", "tree-bytes 40")
        compare_outputs(before, validate_mcts(after))
        with self.assertRaisesRegex(ValueError, "output differs"):
            compare_outputs(before, validate_mcts(after.replace("prior 1", "prior 0.9")))
        for line, error in (("movestats root", "unexpected PV-MCTS bench line"),
                            ("movestats move", "expected a root and at least one candidate"),
                            ("summary", "needs a header and a final summary")):
            trimmed = "\n".join(row for row in output.splitlines() if not row.startswith(f"info string {line} "))
            with self.subTest(line=line), self.assertRaisesRegex(ValueError, error):
                validate_mcts(trimmed)
        with self.assertRaisesRegex(ValueError, "summary does not match"):
            validate_mcts(output.replace("summary simulations 1", "summary simulations 2"))

    def test_process_failure_is_not_a_successful_bench(self):
        with tempfile.TemporaryDirectory() as directory:
            engine = Path(directory) / "engine"
            engine.write_text(f"#!{sys.executable}\nprint('info string end')\nraise SystemExit(7)\n", encoding="utf-8")
            engine.chmod(0o700)
            with self.assertRaises(subprocess.CalledProcessError) as raised:
                run_usi(engine, ["bench nodes 1"])
            self.assertEqual(raised.exception.returncode, 7)


if __name__ == "__main__":
    unittest.main()
