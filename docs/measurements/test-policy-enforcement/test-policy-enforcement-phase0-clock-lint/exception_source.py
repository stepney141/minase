"""Locate exception attributes and their syntactic scopes in the scratch tree."""

from dataclasses import dataclass
from pathlib import Path
import re
import subprocess

from tree_sitter import Language, Parser
import tree_sitter_rust

PARSER = Parser(Language(tree_sitter_rust.language()))
TARGET = re.compile(r"\bclippy\s*::\s*disallowed_methods\b")
EXPECT = re.compile(r'\#\[\s*expect\(\s*clippy\s*::\s*disallowed_methods\s*,\s*reason\s*=\s*"[^"\n]+"\s*,?\s*\)\s*\]', re.S)
TRIVIA = {"attribute_item", "line_comment", "block_comment"}


@dataclass(frozen=True)
class ExceptionSite:
    path: str
    function: str
    attr: str
    scope: str
    start: int
    end: int


def function_name(node):
    names = []
    while node:
        if node.type in {"function_item", "mod_item"}:
            names.append(node.child_by_field_name("name").text.decode())
        if node.type == "impl_item":
            target = node.child_by_field_name("type").text.decode()
            trait = node.child_by_field_name("trait")
            names.append(f"<{target} as {trait.text.decode()}>" if trait else target)
        node = node.parent
    return "::".join(reversed(names))


def nodes(node):
    yield node
    for child in node.named_children:
        yield from nodes(child)


def sites(root: Path):
    files = subprocess.check_output(
        ["git", "-C", str(root), "ls-files", "-z", "--cached", "--others", "--exclude-standard", "--", "crates"],
    ).decode().split("\0")
    for path in sorted(set(files)):
        if not path.endswith(".rs"):
            continue
        source = (root / path).read_bytes()
        if b"disallowed_methods" not in source:
            continue
        for node in nodes(PARSER.parse(source).root_node):
            if node.type not in {"attribute_item", "inner_attribute_item"}:
                continue
            attr = node.text.decode()
            if not TARGET.search(attr) or not re.search(r"\b(allow|expect)\s*\(", attr):
                continue
            location = f"{path}:{node.start_point.row + 1}"
            if not EXPECT.fullmatch(attr) or node.type != "attribute_item":
                raise ValueError(f"{location}: expected a local expect with a reason")
            scope = node.next_named_sibling
            while scope and scope.type in TRIVIA:
                scope = scope.next_named_sibling
            if not scope or scope.type not in {"let_declaration", "function_item"}:
                raise ValueError(f"{location}: exception scope must be a let or function")
            yield ExceptionSite(path, function_name(scope), attr, scope.text.decode(), scope.start_byte, scope.end_byte)
