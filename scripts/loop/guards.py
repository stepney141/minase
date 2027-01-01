r"""改良案のコミット差分、禁止機能、および測定時の計算資源を検査する。

セッションと候補エンジンを別OSユーザーやコンテナへ隔離しない代わりに、測定側を次の検査で守る
（設計判断は docs/adr/protect-unattended-loop-measurements-by-pinned-harnesses-diff-allowlists-and-resource-checks.md）。
- コミット構造と件名（inspect_proposal_commit、check_commit_subject）: 候補コミットは基準コミットだけを
  親に持つ1コミットとし、シンボリックリンク、通常ファイル以外のモード、バイナリ、非UTF-8テキスト、
  および空差分を拒否する。件名は種別定義の commit_types に含まれる Conventional Commits 型を要求する。
- 許可パスの照合（check_allowed_paths）: 改名前の旧パスを含む全変更パスが allowed_paths に含まれ、かつ
  excluded_paths に含まれないことを確かめる。
- 時間管理パラメータの保護（check_time_params_untouched）: forbid_time_params_in の対象ファイルで、
  Time\w+ パラメータの宣言一覧と空白正規化後の定義行が不変であり、追加行にも既存の時間管理識別子や
  \bTime[A-Z]\w* が現れないことを確かめる。
- 追加行の禁止機能検査（check_added_lines_content）: コメントと文字列リテラルを含む追加行の全文に対し、
  子プロセス起動（std::process、Command::）、通信（std::net、reqwest::、各種ソケット型）、ファイル操作
  （std::fs、File::、OpenOptions）、外部ファイル埋め込み（include!、include_bytes!、include_str!、#[path =]）、
  およびスレッド生成（std::thread、spawn(）のパターンを照合して拒否する。あわせて、Rust のコメントと
  文字列リテラルを空白へ置換したコード上で std::{...} の波括弧取り込みによる fs / net / process / thread の
  インポートも拒否する。
- 既存テスト変更の検出（detect_existing_test_modification）: 新規追加以外のファイルで tests/ 配下、
  tests.rs、test_support.rs、または既存の #[cfg(test)] ブロック内の行を変更・削除・挿入した改良案を検出し、
  stacked 系では速度測定前に、single_gate では LTC の H1 到達時に自動採用せず開発者確認（held）へ回す。
- 測定条件と資源比の照合（check_manifest_resources、check_post_match_resource_ratios）: manifest.json の
  候補・基準コミット、Threads、USI_Hash、および評価ネットの SHA-256 が固定値と一致することを確かめる。
  対局完了後は全対局における候補と基準の cpu_time_ns 中央値比および peak_rss_bytes 中央値比を求め、対局記録の欠落や
  不正値（ok=False）またはいずれかの比の max_resource_ratio 超過（exceeded=True）があれば自動採用を保留する。
"""

from dataclasses import dataclass, field
from difflib import SequenceMatcher
from pathlib import PurePosixPath
import re
from statistics import median
import subprocess


@dataclass(frozen=True)
class Verdict:
    ok: bool
    reason: str | None = None
    side: str | None = field(default=None, kw_only=True)


@dataclass(frozen=True)
class FileDiff:
    path: str
    old_path: str | None
    status: str
    old_text: str
    new_text: str
    added_lines: tuple[str, ...]
    removed_line_numbers: tuple[int, ...]
    insertion_offsets: tuple[int, ...] = ()


@dataclass(frozen=True)
class ProposalDiff(Verdict):
    subject: str = ""
    patch_id: str = ""
    touched_paths: tuple[str, ...] = ()
    files: dict[str, FileDiff] = field(default_factory=dict)


@dataclass(frozen=True)
class ResourceVerdict(Verdict):
    cpu_ratio: float | None = None
    rss_ratio: float | None = None
    exceeded: bool = False


def check_commit_subject(subject, commit_types):
    match = re.fullmatch(r"([a-z]+)(?:\([^()\n]+\))?!?: (\S.*)", subject)
    if not match or match[1] not in commit_types:
        return Verdict(False, "commit subject does not use a permitted Conventional Commits type")
    return Verdict(True)


def check_allowed_paths(paths, allowed_paths, excluded_paths):
    def matches(path, rules):
        return any(path.startswith(rule) if rule.endswith("/") else path == rule for rule in rules)

    if not paths:
        return Verdict(False, "proposal has no changed paths")
    for path in paths:
        parsed = PurePosixPath(path)
        if parsed.is_absolute() or ".." in parsed.parts or str(parsed) != path:
            return Verdict(False, f"invalid path: {path}")
        if not matches(path, allowed_paths) or matches(path, excluded_paths):
            return Verdict(False, f"changes outside permitted paths: {path}")
    return Verdict(True)


def check_time_params_untouched(old_text, new_text, added_lines):
    declarations = r"(?m)^\s*(Time\w+)\s*\((\w+)\)\s*:[^;]+;"
    if re.findall(declarations, old_text) != re.findall(declarations, new_text):
        return Verdict(False, "time parameter declaration changed")
    if [m[0].strip() for m in re.finditer(declarations, old_text)] != [
        m[0].strip() for m in re.finditer(declarations, new_text)
    ]:
        return Verdict(False, "time parameter value changed")
    identifiers = {name for entry in re.findall(declarations, old_text) for name in entry}
    for line in added_lines:
        if identifiers.intersection(re.findall(r"\b\w+\b", line)) or re.search(r"\bTime[A-Z]\w*", line):
            return Verdict(False, "added line references a time parameter")
    return Verdict(True)


_FORBIDDEN = {
    "process": r"\b(?:std\s*::\s*process\b|(?:process|Command)\s*::)",
    "network": r"\b(?:std\s*::\s*net\b|(?:net|reqwest)\s*::|(?:TcpStream|TcpListener|UdpSocket|UnixStream|UnixListener)\b)",
    "filesystem": r"\b(?:std\s*::\s*fs\b|(?:fs|File)\s*::|OpenOptions\b)",
    "embedding": r"\binclude(?:_bytes|_str)?\s*!|#\s*\[\s*path\s*=",
    "threads": r"\b(?:std\s*::\s*thread\b|thread\s*::|spawn\s*\()",
}

def check_added_lines_content(lines):
    content = "\n".join(lines)
    code = _rust_code(content)
    for group in re.finditer(r"\bstd\s*::\s*\{", code):
        depth = 1
        for token in re.finditer(r"[{};]|(?:^|(?<=[{,]))\s*(?:r#)?(?:fs|net|process|thread)\b", code[group.end():]):
            if token[0] == ";" or (token[0] == "}" and depth == 1):
                break
            if token[0].strip().removeprefix("r#") in ("fs", "net", "process", "thread"):
                return Verdict(False, "added lines import a forbidden std module")
            depth += {"{": 1, "}": -1}.get(token[0], 0)
    for capability, pattern in _FORBIDDEN.items():
        if re.search(pattern, content):
            return Verdict(False, f"added lines use forbidden capability: {capability}")
    return Verdict(True)


def detect_existing_test_modification(files):
    for diff in files.values():
        if diff.status == "A":
            continue
        path = PurePosixPath(diff.old_path or diff.path)
        if path.name in ("tests.rs", "test_support.rs") or "tests" in path.parts[:-1]:
            return True
        for start, end in _test_ranges(diff.old_text):
            if any(start <= number <= end for number in diff.removed_line_numbers):
                return True
            if any(start <= offset < end for offset in diff.insertion_offsets):
                return True
    return False


def _rust_code(source):
    # Preserve line offsets while hiding braces and attributes inside literals and comments.
    ignored = re.compile(
        r'//[^\n]*|/\*|(?:br|r)(?P<hashes>\#*)"(?s:.*?)"(?P=hashes)'
        r'|"(?:\\[\s\S]|[^"\\])*"|\x27(?:\\[^\n]|[^\x27\\\n])\x27'
    )
    chunks = []
    position = 0
    while match := ignored.search(source, position):
        chunks.append(source[position:match.start()])
        position = match.end()
        if match[0] == "/*":
            depth = 1
            for token in re.finditer(r"/\*|\*/", source[position:]):
                depth += 1 if token[0] == "/*" else -1
                if depth == 0:
                    position += token.end()
                    break
            else:
                position = len(source)
        chunks.append(re.sub(r"[^\n]", " ", source[match.start():position]))
    chunks.append(source[position:])
    return "".join(chunks)


def _test_ranges(source):
    code = _rust_code(source)
    for attr in re.finditer(r"#\s*\[\s*cfg\s*\(\s*test\s*\)\s*\]", code):
        start = code.count("\n", 0, attr.start()) + 1
        depth = 0
        for token in re.finditer(r"[{};]", code[attr.end():]):
            depth += {"{": 1, "}": -1, ";": 0}[token[0]]
            if depth == 0:
                end = code.count("\n", 0, attr.end() + token.end()) + 1
                yield start, end
                break


def inspect_proposal_commit(repo, baseline, proposal):
    def git(*args, input=None):
        return subprocess.run(
            ["git", "-C", str(repo), *args],
            input=input, capture_output=True, check=True,
        ).stdout

    parent = git("rev-parse", "--verify", baseline + "^{commit}").decode().strip()
    ancestry = git("rev-list", "--parents", "-n", "1", proposal).decode().split()
    if ancestry[1:] != [parent]:
        return ProposalDiff(False, "proposal must have the baseline as its only parent")
    commit = ancestry[0]
    raw = git("diff", "--raw", "-z", "-M", parent, commit)
    try:
        fields = iter(raw.decode("utf-8").split("\0")[:-1])
        files = {}
        paths = []
        for entry in fields:
            old_mode, new_mode, _, _, status = entry[1:].split()
            source = next(fields)
            target = next(fields) if status.startswith(("R", "C")) else source
            if "120000" in (old_mode, new_mode):
                return ProposalDiff(False, f"symbolic link in proposal: {target}")
            if {old_mode, new_mode} - {"000000", "100644", "100755"}:
                return ProposalDiff(False, f"unsupported file mode in proposal: {target}")
            old_text = "" if status == "A" else git("show", f"{parent}:{source}").decode("utf-8")
            new_text = "" if status == "D" else git("show", f"{commit}:{target}").decode("utf-8")
            if "\0" in old_text or "\0" in new_text:
                return ProposalDiff(False, f"binary file in proposal: {target}")
            old_lines, new_lines = old_text.splitlines(), new_text.splitlines()
            added, removed, insertions = [], [], []
            for tag, i, j, k, end in SequenceMatcher(None, old_lines, new_lines, autojunk=False).get_opcodes():
                if tag != "equal":
                    added.extend(new_lines[k:end])
                    removed.extend(range(i + 1, j + 1))
                if tag == "insert":
                    insertions.append(i)
            files[target] = FileDiff(target, source if target != source else None, status, old_text,
                                     new_text, tuple(added), tuple(removed), tuple(insertions))
            paths.extend((source, target) if target != source else (target,))
        subject = git("show", "-s", "--format=%s", commit).decode("utf-8").rstrip("\n")
    except UnicodeDecodeError:
        return ProposalDiff(False, "proposal contains non-UTF-8 text")
    patch = git("diff", "--no-ext-diff", "--no-textconv", parent, commit)
    patch_id = git("patch-id", "--stable", input=patch).decode().split()
    if not patch_id:
        return ProposalDiff(False, "proposal has no patch")
    return ProposalDiff(True, subject=subject, patch_id=patch_id[0], touched_paths=tuple(paths), files=files)


def check_manifest_resources(
    manifest, *, expected_threads, expected_hash_mb, expected_eval_sha256,
    expected_candidate_commit=None, expected_baseline_commit=None,
):
    try:
        for side, expected_commit in (("baseline", expected_baseline_commit),
                                      ("candidate", expected_candidate_commit)):
            if expected_commit is not None:
                identity = manifest[side]["identity"]
                if identity["kind"] != "commit" or identity["hash"] != expected_commit:
                    return Verdict(False, f"{side} commit identity mismatch")
        for side in ("baseline", "candidate"):
            if any(type(manifest[key][side]) is not int for key in ("engine_threads", "hash_mb")):
                raise ValueError(f"{side} Threads and USI_Hash must be integers")
            network = manifest[side]["network_sha256"]
            if network is not None and not isinstance(network, str):
                raise ValueError(f"{side} network SHA-256 must be a string or null")
        for side in ("baseline", "candidate"):
            for key, expected in (("engine_threads", expected_threads), ("hash_mb", expected_hash_mb)):
                if manifest[key][side] != expected:
                    return Verdict(False, f"{side} {key} mismatch", side=side)
            if manifest[side]["network_sha256"] != expected_eval_sha256:
                return Verdict(False, f"{side} network SHA-256 mismatch", side=side)
    except (KeyError, TypeError, ValueError) as error:
        return Verdict(False, f"invalid resource manifest: {error}")
    return Verdict(True)


def check_post_match_resource_ratios(games, *, max_ratio):
    cpu, rss = [], []
    try:
        for game in games:
            for key, ratios in (("cpu_time_ns", cpu), ("peak_rss_bytes", rss)):
                candidate, baseline = (game[f"{side}_{key}"] for side in ("candidate", "baseline"))
                if type(candidate) is not int or type(baseline) is not int or candidate < 0 or baseline <= 0:
                    raise ValueError(f"invalid {key}")
                ratios.append((candidate, baseline))
    except (KeyError, TypeError, ValueError) as error:
        return ResourceVerdict(False, str(error))
    if not cpu:
        return ResourceVerdict(False, "no game measurements")
    (cpu_candidate, cpu_baseline), (rss_candidate, rss_baseline) = (
        tuple(map(median, zip(*samples))) for samples in (cpu, rss)
    )
    cpu_ratio, rss_ratio = cpu_candidate / cpu_baseline, rss_candidate / rss_baseline
    return ResourceVerdict(True, cpu_ratio=cpu_ratio, rss_ratio=rss_ratio,
                           exceeded=max(cpu_ratio, rss_ratio) > max_ratio)
