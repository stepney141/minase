#!/usr/bin/env python3
"""Keep integration tests' references to the minase binary in the shared launcher."""

import re
from pathlib import Path


LAUNCHER = Path("crates/minase/tests/common/engine.rs")
BINARY_REFERENCE = re.compile(
    r"\bCARGO_BIN_EXE_minase(?![\w-])"
    r"|\btarget/(?:[\w.-]+/)*(?:debug|release)/minase(?:\.exe)?\b(?![\w./-])"
)


def binary_references(root: Path) -> list[tuple[Path, int]]:
    """Find the Cargo binary key and literal Cargo build paths in Rust test sources."""
    found = []
    for tests in sorted((root / "crates").glob("*/tests")):
        for source in sorted(tests.rglob("*.rs")):
            path = source.relative_to(root)
            if path == LAUNCHER:
                continue
            for number, line in enumerate(source.read_text(encoding="utf-8").splitlines(), 1):
                if BINARY_REFERENCE.search(line):
                    found.append((path, number))
    return found


def main() -> int:
    root = Path(__file__).resolve().parents[2]
    references = binary_references(root)
    for path, number in references:
        print(f"{path}:{number}: use the shared minase launcher ({LAUNCHER})")
    return int(bool(references))


if __name__ == "__main__":
    raise SystemExit(main())
