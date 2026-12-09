#!/usr/bin/env python3
"""Allow Rust's test cfg only on modules excluded from production builds."""

import re
from collections.abc import Iterator
from itertools import product
from pathlib import Path


# Keep literals opaque to the policy scan, but keep their spelling for cfg values.
TOKEN = re.compile(
    r'(?P<space>\s+)|(?P<comment>//[^\n]*|/\*)'
    r'|(?P<raw>(?:br|cr|r)(?P<hashes>\#*)")'
    r'|(?P<string>[bc]?"(?:[^"\\]|\\[\s\S])*")'
    r"|(?P<char>b?'(?:[^'\\\n\r\t]|\\(?:x[0-9a-fA-F]{2}|u\{[0-9a-fA-F_]+\}|[^\n\r]))')"
    r"|(?P<name>(?:r#|')?(?:[^\W\d]|_)\w*)|(?P<other>.)"
)
ESCAPE = re.compile(r'\\(?:x([0-9a-fA-F]{2})|u\{([0-9a-fA-F_]+)\}|\n[ \t\n\r]*|([nrt0\\\'\"]))')
ESCAPED_CHAR = {'n': '\n', 'r': '\r', 't': '\t', '0': '\0', '\\': '\\', '"': '"', "'": "'"}
BLOCK_COMMENT_MARKER = re.compile(r'/\*|\*/')
GROUP_END = {'(': ')', '[': ']', '{': '}'}
TEST_NAMES = ('test', 'r#test')
CFG_NAMES = ('cfg', 'r#cfg')


def block_comment_end(text: str, start: int) -> int:
    depth = 1
    for marker in BLOCK_COMMENT_MARKER.finditer(text, start):
        depth += 1 if marker[0] == '/*' else -1
        if not depth:
            return marker.end()
    raise ValueError('unterminated block comment')


def rust_tokens(text: str) -> Iterator[tuple[str, int]]:
    start = 0
    line = 1
    while start < len(text):
        match = TOKEN.match(text, start)
        assert match is not None
        end = match.end()
        if match['comment'] == '/*':
            end = block_comment_end(text, end)
        elif match['raw'] is not None:
            closing = '"' + match['hashes']
            end = text.index(closing, end) + len(closing)
        elif match['name'] is not None:
            # Rust identifiers can also contain combining marks after their first character.
            while end < len(text) and ('a' + text[end]).isidentifier():
                end += 1
        if match['space'] is None and match['comment'] is None:
            yield text[start:end], line
        line += text.count('\n', start, end)
        start = end


def after_group(tokens: list[str], start: int) -> int:
    opening = tokens[start]
    closing = GROUP_END[opening]
    depth = 1
    for index in range(start + 1, len(tokens)):
        token = tokens[index]
        if token == opening:
            depth += 1
        elif token == closing:
            depth -= 1
            if not depth:
                return index + 1
    raise ValueError(f'unclosed {opening}')


def is_module_declaration(tokens: list[str], index: int) -> bool:
    while tokens[index:index + 2] == ['#', '[']:
        index = after_group(tokens, index + 1)
    if tokens[index:index + 1] == ['pub']:
        index += 1
        if tokens[index:index + 1] == ['(']:
            index = after_group(tokens, index)
    declaration = tokens[index:index + 3]
    return (
        len(declaration) == 3
        and declaration[0] == 'mod'
        and declaration[1].removeprefix('r#').isidentifier()
        and declaration[2] in (';', '{')
    )


def cfg_string(literal: str) -> str:
    if literal.startswith('r'):
        quote = literal.index('"')
        return literal[quote + 1:len(literal) - quote]

    def unescape(match: re.Match[str]) -> str:
        if match[1] or match[2]:
            return chr(int((match[1] or match[2]).replace('_', ''), 16))
        return '' if match[3] is None else ESCAPED_CHAR[match[3]]

    return ESCAPE.sub(unescape, literal[1:-1])


Atom = tuple[str, str | None]
Condition = bool | Atom | tuple[str, list['Condition']]


def may_hold_in_production(tokens: list[str]) -> bool:
    index = 0
    atoms: set[Atom] = set()

    def parse() -> Condition:
        nonlocal index
        name = tokens[index].removeprefix('r#')
        index += 1
        if index < len(tokens) and tokens[index] == '(':
            index += 1
            operands = []
            while tokens[index] != ')':
                operands.append(parse())
                if tokens[index] == ')':
                    break
                if tokens[index] != ',':
                    raise ValueError('expected a comma in cfg predicates')
                index += 1
            index += 1
            return name, operands
        value = None
        if index < len(tokens) and tokens[index] == '=':
            value = cfg_string(tokens[index + 1])
            index += 2
        elif name == 'true':
            return True
        elif name in ('test', 'false'):
            return False
        if (name, value) == ('feature', 'test-util'):
            return False
        atom = (name, value)
        atoms.add(atom)
        return atom

    def evaluate(condition: Condition, values: dict[Atom, bool]) -> bool:
        if isinstance(condition, bool):
            return condition
        name, operand = condition
        if isinstance(operand, list):
            if name == 'all':
                return all(evaluate(child, values) for child in operand)
            if name == 'any':
                return any(evaluate(child, values) for child in operand)
            if name == 'not' and len(operand) == 1:
                return not evaluate(operand[0], values)
            raise ValueError(f'invalid cfg predicate: {name}')
        return values[name, operand]

    condition = parse()
    if index < len(tokens) and tokens[index:] != [',']:
        raise ValueError('unexpected tokens after cfg predicate')
    variables = sorted(atoms, key=lambda atom: (atom[0], atom[1] is not None, atom[1]))
    return any(
        evaluate(condition, dict(zip(variables, values)))
        for values in product((False, True), repeat=len(variables))
    )


def test_cfg_uses(text: str) -> Iterator[tuple[int, str | None]]:
    """Yield each test cfg's line and reason, or None for an allowed declaration."""
    tokens = []
    candidates = []
    for token, line in rust_tokens(text):
        if token == '#' or token in CFG_NAMES:
            candidates.append((len(tokens), line))
        tokens.append(token)
    for index, line in candidates:
        token = tokens[index]
        if token == '#':
            attribute = index + 1
            inner = tokens[attribute:attribute + 1] == ['!']
            attribute += inner
            if tokens[attribute:attribute + 1] != ['[']:
                continue
            head = tokens[attribute + 1:attribute + 3]
            if len(head) != 2 or head[1] != '(':
                continue
            kind = head[0].removeprefix('r#')
            if kind not in ('cfg', 'cfg_attr'):
                continue
            end = after_group(tokens, attribute + 2)
            condition = tokens[attribute + 3:end - 1]
            if not any(word in TEST_NAMES for word in condition):
                continue
            if inner:
                yield line, 'inner attributes must not use the test cfg'
            elif kind == 'cfg_attr':
                yield line, 'cfg_attr must not use the test cfg'
            elif not is_module_declaration(tokens, end + 1):
                yield line, 'the test cfg is allowed only on a child module declaration'
            elif may_hold_in_production(condition):
                yield line, 'a module guarded by the test cfg must be excluded from production'
            else:
                yield line, None
        elif index + 2 < len(tokens) and tokens[index + 1] == '!' and tokens[index + 2] in GROUP_END:
            end = after_group(tokens, index + 2)
            if any(word in TEST_NAMES for word in tokens[index + 3:end - 1]):
                yield line, 'cfg! must not use the test cfg'


def violations(root: Path) -> Iterator[tuple[Path, int, str]]:
    for source in sorted((root / 'crates').rglob('*.rs')):
        for line, reason in test_cfg_uses(source.read_text(encoding='utf-8')):
            if reason is not None:
                yield source.relative_to(root), line, reason


def main() -> int:
    root = Path(__file__).resolve().parents[2]
    failed = False
    for path, line, reason in violations(root):
        print(f'{path}:{line}: {reason}')
        failed = True
    return int(failed)


if __name__ == '__main__':
    raise SystemExit(main())
