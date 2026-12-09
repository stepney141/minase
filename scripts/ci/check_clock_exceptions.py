#!/usr/bin/env python3
"""Run Clippy and compare its clock and wait exceptions with the approved inventory."""

from collections import Counter, defaultdict
from dataclasses import dataclass
import json
from pathlib import Path
import re
import subprocess
import sys

from tree_sitter import Language, Parser
import tree_sitter_rust


LINT = "clippy::disallowed_methods"
MATRIX = (
    ("--workspace", "--all-targets"),
    ("--workspace", "--lib", "--bins"),
    ("-p", "minase", "--all-targets", "--features", "search-stats,tuning"),
    ("-p", "minase", "--all-targets", "--features", "embedded-pst-search"),
)
HEADER = "path\tfunction\toperation\tcount"
TARGET = re.compile(rb"\bclippy\s*::\s*disallowed_methods\b")
SUPPRESSION = re.compile(rb"\b(?:allow|expect)\s*\(")
LOCAL_EXPECT = re.compile(
    rb'#\[\s*expect\s*\(\s*clippy\s*::\s*disallowed_methods\s*,\s*'
    rb'reason\s*=\s*"((?:[^"\\]|\\.)+)"\s*,?\s*\)\s*\]'
)
TRIVIA = {"attribute_item", "line_comment", "block_comment"}
Row = tuple[str, str, str]


@dataclass(frozen=True, order=True)
class Occurrence:
    path: str
    start: int
    end: int
    line: int
    operation: str


@dataclass(frozen=True)
class Site:
    function: str
    start: int
    end: int
    line: int


def function_name(scope) -> str:
    names = []
    node = scope
    while node is not None:
        if node.type in {"function_item", "mod_item"}:
            names.append(node.child_by_field_name("name").text.decode())
        elif node.type == "impl_item":
            target = re.sub(rb"\s+", b"", node.child_by_field_name("type").text).decode()
            trait = node.child_by_field_name("trait")
            if trait:
                trait_name = re.sub(rb"\s+", b"", trait.text).decode()
                target = f"<{target} as {trait_name}>"
            names.append(target)
        node = node.parent
    return "::".join(reversed(names))


def find_sites(parser: Parser, path: str, source: bytes) -> list[Site]:
    if b"disallowed_methods" not in source:
        return []
    sites = []
    pending = [parser.parse(source).root_node]
    while pending:
        node = pending.pop()
        if node.type not in {"attribute_item", "inner_attribute_item"}:
            pending.extend(reversed(node.named_children))
            continue
        attr = node.text
        if not TARGET.search(attr) or not SUPPRESSION.search(attr):
            continue
        line = node.start_point.row + 1
        location = f"{path}:{line}"
        if path.startswith("crates/minase-core/"):
            raise ValueError(f"{location}: minase-core must not have clock exceptions")
        match = LOCAL_EXPECT.fullmatch(attr)
        if node.type != "attribute_item" or not match or not match[1].strip():
            raise ValueError(f"{location}: use a local #[expect({LINT}, reason = \"…\")] only")
        scope = node.next_named_sibling
        while scope is not None and scope.type in TRIVIA:
            scope = scope.next_named_sibling
        if scope is None or scope.type not in {"let_declaration", "function_item"}:
            raise ValueError(f"{location}: exception scope must be a let statement or function")
        if scope.type == "let_declaration":
            enclosing = scope.parent
            while enclosing is not None and enclosing.type != "function_item":
                enclosing = enclosing.parent
            if enclosing is None:
                raise ValueError(f"{location}: exception must belong to a function")
        sites.append(Site(function_name(scope), scope.start_byte, scope.end_byte, line))
    return sites


def rust_sources(root: Path) -> dict[str, bytes]:
    paths = subprocess.check_output(
        ["git", "ls-files", "-z", "--cached", "--others", "--exclude-standard", "--", "crates"],
        cwd=root,
    ).decode().split("\0")
    return {path: (root / path).read_bytes() for path in set(paths) if path.endswith(".rs")}


def cargo_occurrences(root: Path, configurations=MATRIX) -> set[Occurrence]:
    hits = set()
    for args in configurations:
        # Forcing this one lint exposes approved calls too. The inventory checks every hit;
        # all other warnings (including unfulfilled expectations) still fail through Clippy.
        command = ["cargo", "clippy", *args, "--message-format=json", "--",
                   "-D", "warnings", "--force-warn", LINT]
        print(" ".join(command), flush=True)
        finished = False
        with subprocess.Popen(command, cwd=root, stdout=subprocess.PIPE, text=True) as process:
            for line in process.stdout:
                event = json.loads(line)
                if event["reason"] == "build-finished":
                    finished = event["success"]
                if event["reason"] != "compiler-message":
                    continue
                message = event["message"]
                if (message["code"] or {}).get("code") != LINT:
                    if message["rendered"]:
                        print(message["rendered"], file=sys.stderr, end="")
                    continue
                operation = re.fullmatch(r"use of a disallowed method `([^`]+)`", message["message"])
                spans = [span for span in message["spans"] if span["is_primary"]]
                if not operation or not spans:
                    raise ValueError(f"cannot read {LINT} diagnostic: {message['message']}")
                for span in spans:
                    path = Path(span["file_name"])
                    if path.is_absolute() and path.is_relative_to(root):
                        path = path.relative_to(root)
                    hits.add(Occurrence(path.as_posix(), span["byte_start"], span["byte_end"],
                                        span["line_start"], operation[1]))
            if process.wait() or not finished:
                raise ValueError(f"Clippy failed: {' '.join(args)}")
    return hits


def actual(sources: dict[str, bytes], occurrences: set[Occurrence]) -> tuple[Counter[Row], list[str]]:
    parser = Parser(Language(tree_sitter_rust.language()))
    by_path = defaultdict(list)
    for hit in sorted(occurrences):
        by_path[hit.path].append(hit)
    counts = Counter()
    errors = []
    for path in sorted(sources.keys() | by_path.keys()):
        sites = find_sites(parser, path, sources[path]) if path in sources else []
        uses = Counter()
        for hit in by_path[path]:
            covering = [site for site in sites if site.start <= hit.start < hit.end <= site.end]
            if len(covering) != 1:
                errors.append(f"{path}:{hit.line}: {hit.operation} needs exactly one local expect")
                continue
            site, = covering
            uses[site] += 1
            counts[path, site.function, hit.operation] += 1
        for site in sites:
            if uses[site] != 1:
                errors.append(f"{path}:{site.line}: {site.function}: expected one operation, found {uses[site]}")
    return counts, errors


def approved(text: str) -> Counter[Row]:
    lines = text.splitlines()
    if not lines or lines[0] != HEADER:
        raise ValueError(f"inventory must start with {HEADER!r}")
    entries = Counter()
    for number, line in enumerate(lines[1:], 2):
        fields = line.split("\t")
        if len(fields) != 4 or not all(fields) or not re.fullmatch(r"[1-9][0-9]*", fields[3]):
            raise ValueError(f"invalid inventory row {number}: {line}")
        path, function, operation, count = fields
        key = (path, function, operation)
        if key in entries:
            raise ValueError(f"duplicate inventory row {number}: {line}")
        entries[key] = int(count)
    return entries


def differences(expected: Counter[Row], observed: Counter[Row]) -> list[str]:
    diff = []
    for key in sorted(expected.keys() | observed.keys()):
        if expected[key] != observed[key]:
            for mark, count in (("-", expected[key]), ("+", observed[key])):
                if count:
                    diff.append(f"{mark} " + "\t".join((*key, str(count))))
    return diff


def main() -> int:
    root = Path(__file__).resolve().parents[2]
    try:
        expected = approved(Path(__file__).with_name("clock_exceptions.tsv").read_text(encoding="utf-8"))
        observed, errors = actual(rust_sources(root), cargo_occurrences(root))
        errors.extend(differences(expected, observed))
    except (OSError, ValueError, subprocess.CalledProcessError) as error:
        errors = [str(error)]
    if errors:
        print("\n".join(errors), file=sys.stderr)
        return 1
    print(f"Clock exceptions: {sum(observed.values())} operations match the inventory")
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
