#!/usr/bin/env python3
"""Deduplicate Clippy diagnostics and name enclosing Rust functions."""

from collections import Counter, defaultdict
from functools import cache
import csv
import json
from pathlib import Path
import re
import subprocess

from tree_sitter import Language, Parser
import tree_sitter_rust

HERE = Path(__file__).resolve().parent
ROOT = HERE / "tree"
PARSER = Parser(Language(tree_sitter_rust.language()))


@cache
def parsed(path):
    source = subprocess.check_output(["git", "-C", str(ROOT), "show", f"HEAD:{path}"])
    return source, PARSER.parse(source)


def context(path, offset):
    source, tree = parsed(path)
    node = tree.root_node.named_descendant_for_byte_range(offset, offset + 1)
    parts = []
    gate = []
    is_test = bool(set(Path(path).parts) & {"tests", "tests.rs", "test_util", "test_util.rs", "test_support", "test_support.rs", "history_test_support.rs"})
    function_line = None
    while node:
        if node.type in {"function_item", "mod_item", "impl_item"}:
            name = node.child_by_field_name("name")
            if node.type == "impl_item":
                name = node.child_by_field_name("type")
                trait = node.child_by_field_name("trait")
                if trait:
                    parts.append(f"<{name.text.decode()} as {trait.text.decode()}>")
                    name = None
            if name:
                parts.append(name.text.decode())
            if node.type == "function_item" and function_line is None:
                function_line = node.start_point.row + 1
            prev = node.prev_named_sibling
            while prev and prev.type in {"attribute_item", "line_comment", "block_comment"}:
                attr = prev.text.decode()
                if re.search(r'\b(?:cfg\s*\(\s*test\s*\)|test\s*\])', attr):
                    is_test = True
                if prev.type == "attribute_item" and "cfg(" in attr:
                    gate.append(attr)
                prev = prev.prev_named_sibling
        node = node.parent
    assert function_line is not None, (path, source[offset:offset + 40])
    return "::".join(reversed(parts)), function_line, "test" if is_test else "prod", " ".join(reversed(gate))


def main():
    hits = defaultdict(set)
    for variant in ("default", "stats-tuning", "embedded"):
        for line in (HERE / f"{variant}.jsonl").open():
            event = json.loads(line)
            if event["reason"] != "compiler-message":
                continue
            message = event["message"]
            if (message["code"] or {}).get("code") != "clippy::disallowed_methods":
                continue
            operation = message["message"].split("`")[1]
            for s in message["spans"]:
                if s["is_primary"]:
                    name = event["package_id"].split("#")[-1].split("@")[0]
                    if name not in {"minase", "minase-core", "minase-trainer"}:
                        name = Path(s["file_name"]).parts[1]
                    hits[name, s["file_name"], s["line_start"], s["column_start"], s["byte_start"], operation].add(variant)

    counts = Counter()
    operations = Counter()
    functions = defaultdict(set)
    with (HERE / "uses.tsv").open("w") as file:
        tsv = csv.writer(file, delimiter="\t", lineterminator="\n")
        tsv.writerow(["crate", "path", "line", "column", "function", "operation", "kind", "feature-only-in-matrix", "cfg-in-file"])
        for (crate, path, line, col, offset, operation), variants in sorted(hits.items()):
            fn, fn_line, kind, gates = context(path, offset)
            tsv.writerow([crate, path, line, col, fn, operation, kind, ",".join(sorted(variants - {"default"})) if "default" not in variants else "no", gates])
            counts[crate, kind] += 1
            operations[operation, crate, kind] += 1
            functions[crate, kind].add((path, fn_line))
    for crate in ("minase", "minase-core", "minase-trainer"):
        for kind in ("prod", "test"):
            print(crate, kind, counts[crate, kind], len(functions[crate, kind]))
    for (operation, crate, kind), n in sorted(operations.items()):
        print(operation, crate, kind, n)


if __name__ == "__main__":
    main()
