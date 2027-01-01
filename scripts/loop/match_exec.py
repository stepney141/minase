"""対局ハーネスの結果と保存記録を読み取り、段階ゲートの遷移判定と測定記録の描画を行う。

主な仕様は次のとおりである。
- GSPRT 出力と保存記録の照合（parse_gsprt_stdout、inspect_match_records）: 標準出力の要約行からシード、
  ペア数、有効ペア数、破棄ペア数、ペンタノミアル度数、LLR、判定（H0 / H1 / pending）、異常内訳、および経過秒数を
  読み取り、実行ディレクトリの manifest.json、summary.json、invocations.json、および pairs/*.json から再集計した
  候補側・基準側の異常件数（illegal_moves、crashes、timeouts、time_forfeits、rejected_moves）と照合する。
- 異常時の扱い（evaluate_faults）: 基準側に異常がある場合、またはそのループ実行の最初の対局測定で候補側に
  異常が出た場合は環境や共通基盤の異常とみなして needs_investigation とする。2回目以降の測定で候補側だけに
  異常が出た場合はその候補を棄却（reject_candidate）する。
- 段階ゲート判定（decide_staged_gate）: docs/guides/sprt.md の規則に従い GateAction を返す。
  - STC: H1、または stc_max_pairs（既定 3,000 ペア）到達時に pending かつ LLR >= 0 なら advance_to_ltc を返す。
    H0、または上限到達時に LLR < 0 なら reject を返す。途中停止（summary=None を含む）は resume_same_dir を返す。
  - LTC: H1 かつ異常0件なら、資源比の欠落・超過（resource_ratio_exceeded）または既存テスト変更
    （modifies_existing_tests）がある場合は hold_for_user を、なければ adopt を返す（runner._measure は adopt の後に
    マージ用の追加検査を実行し、失敗時は rejected に変える）。H0 は reject を返すが、直前までに実行をまたぐ LTC の H0 が
    2回連続していた場合（3連続目）は needs_investigation を返す。目標ペア数到達時に pending なら
    ltc_extend_step_pairs を足した extend_ltc_pairs を返す（runner._measure は次の目標がシード区間幅 1,000,000 ペアを
    超える場合に needs_investigation とする）。
- 同時対局数と外部測定の検知（compute_loop_concurrency、has_external_measurement_running）: 同時対局数は
  physical_cores - 3（最低4物理コア必須）とし、自身の PID と自身の実行ディレクトリ以外の minase match run /
  minase spsa / match_runner / spsa_runner を検知している間は測定開始を待つ。
- 測定記録（render_measurement_markdown）: 目的、コマンドライン、エンジン、環境、結果、および結論の6節からなる
  Markdown を出力する。
"""

from dataclasses import asdict, dataclass
from enum import StrEnum
import json
from math import isfinite
from pathlib import Path
import re
import shlex


@dataclass(frozen=True)
class FailureBreakdown:
    illegal_moves: int = 0
    crashes: int = 0
    timeouts: int = 0
    time_forfeits: int = 0
    rejected_moves: int = 0

    @property
    def total(self):
        return sum(asdict(self).values())


@dataclass(frozen=True)
class GsprtSummary:
    seed: int
    pairs: int
    valid_pairs: int
    discarded_pairs: int
    pentanomial: tuple[int, ...]
    llr: float
    decision: str
    failures: FailureBreakdown
    elapsed_seconds: float


@dataclass(frozen=True)
class MatchInspection:
    manifest: dict
    invocations: list
    games: tuple[dict, ...]
    completed_pairs: int
    discarded_pairs: int
    candidate_failures: FailureBreakdown
    baseline_failures: FailureBreakdown
    active_wall_time_seconds: float
    interrupted: bool
    invocation_active: bool
    integrated_pentanomial: tuple[int, ...]
    integrated_discarded_pairs: int
    integrated_failures: FailureBreakdown


def parse_gsprt_stdout(stdout):
    fields = dict(line.split(": ", 1) for line in stdout.splitlines() if ": " in line)
    if "elapsed" not in fields:
        return None
    try:
        tally = re.fullmatch(r"mode=gsprt pairs=(\d+) valid_pairs=(\d+) discarded_pairs=(\d+)", fields["summary"])
        if not tally:
            raise ValueError("invalid GSPRT tally")
        pairs, valid, discarded = map(int, tally.groups())
        counts = tuple(json.loads(fields["pentanomial"]))
        failures = FailureBreakdown(**{
            key: int(value) for key, value in (part.split("=") for part in fields["engine_failures"].split())
        })
        seed = int(fields["seed"])
        llr = float(fields["llr"])
        elapsed = float(fields["elapsed"].removesuffix(" s"))
        decision = fields["decision"]
        if (
            pairs != valid + discarded or len(counts) != 5
            or any(type(count) is not int or count < 0 for count in counts)
            or sum(counts) != valid or min(asdict(failures).values()) < 0
            or seed < 0 or not isfinite(llr) or not isfinite(elapsed) or elapsed < 0
            or decision not in ("H0", "H1", "pending")
        ):
            raise ValueError("inconsistent GSPRT summary")
        return GsprtSummary(seed, pairs, valid, discarded, counts, llr, decision, failures, elapsed)
    except (KeyError, TypeError, ValueError) as error:
        raise ValueError(f"invalid GSPRT output: {error}") from error


_FAILURE_FIELDS = {
    "illegal_move": "illegal_moves", "crash": "crashes", "timeout": "timeouts",
    "time_forfeit": "time_forfeits", "rejected_move": "rejected_moves",
}


def game_failures(game):
    termination = game["termination"]
    failures = {
        (turn["side"], turn["response"]["reason"])
        for turn in game.get("turns", ())
        if turn["response"]["kind"] == "failure"
    }
    if termination["kind"] == "forfeit":
        failures.add((termination["loser"], termination["reason"]))
    return failures


def inspect_match_records(run_dir, *, integrated_pairs: int | None = None):
    def read(name):
        return json.loads((run_dir / name).read_text())

    try:
        manifest = read("manifest.json")
        summary = read("summary.json")
        invocations = read("invocations.json")
        if not isinstance(manifest, dict) or not isinstance(invocations, list):
            raise ValueError("invalid manifest or invocations")
        candidate, baseline = {}, {}
        games = []
        files = sorted((run_dir / "pairs").glob("*.json"))
        if integrated_pairs is not None and (
            type(integrated_pairs) is not int or not 0 <= integrated_pairs <= len(files)
        ):
            raise ValueError("invalid integrated pair count")
        seen_numbers = set()
        integrated_count = 0
        discarded = integrated_discarded = 0
        pentanomial = [0] * 5
        integrated_failures = {}
        for path in files:
            if not re.fullmatch(r"[0-9]{20}\.json", path.name):
                raise ValueError(f"invalid pair filename: {path.name}")
            number = int(path.stem)
            pair = read(path)
            if (number == 0 or number in seen_numbers
                    or type(pair["pair_number"]) is not int or pair["pair_number"] != number):
                raise ValueError(f"invalid pair number at {path.name}")
            seen_numbers.add(number)
            category = pair["category"]
            if category is not None and (type(category) is not int or not 0 <= category <= 4):
                raise ValueError(f"invalid category at {path.name}")
            if not isinstance(pair["games"], list) or len(pair["games"]) != 2:
                raise ValueError(f"expected two games at {path.name}")
            integrated = integrated_pairs is None or number <= integrated_pairs
            discarded += category is None
            if integrated:
                integrated_count += 1
                if category is None:
                    integrated_discarded += 1
                else:
                    pentanomial[category] += 1
            for game in pair["games"]:
                games.append(game)
                for side, reason in game_failures(game):
                    field = _FAILURE_FIELDS[reason]
                    counts = candidate if side == game["candidate_color"] else baseline
                    counts[field] = counts.get(field, 0) + 1
                    if integrated:
                        integrated_failures[field] = integrated_failures.get(field, 0) + 1
        if integrated_pairs is not None and integrated_count != integrated_pairs:
            raise ValueError("integrated pairs are missing from saved records")
        wall_ns = summary["active_wall_time_ns"]
        interrupted, active = summary["interrupted"], summary["invocation_active"]
        if type(wall_ns) is not int or wall_ns < 0 or type(interrupted) is not bool or type(active) is not bool:
            raise ValueError("invalid match summary fields")
        return MatchInspection(manifest, invocations, tuple(games), len(files), discarded,
                               FailureBreakdown(**candidate), FailureBreakdown(**baseline),
                               wall_ns / 1_000_000_000, interrupted, active, tuple(pentanomial),
                               integrated_discarded, FailureBreakdown(**integrated_failures))
    except (KeyError, OSError, TypeError, ValueError) as error:
        raise ValueError(f"{run_dir}: {error}") from error


class FaultAction(StrEnum):
    NONE = "none"
    NEEDS_INVESTIGATION = "needs_investigation"
    REJECT_CANDIDATE = "reject_candidate"


class GateAction(StrEnum):
    ADVANCE_TO_LTC = "advance_to_ltc"
    REJECT = "reject"
    RESUME_SAME_DIR = "resume_same_dir"
    ADOPT = "adopt"
    HOLD_FOR_USER = "hold_for_user"
    NEEDS_INVESTIGATION = "needs_investigation"
    EXTEND_LTC_PAIRS = "extend_ltc_pairs"


@dataclass(frozen=True)
class GateDecision:
    action: GateAction
    next_target_pairs: int | None = None


def evaluate_faults(*, is_first_match_in_run, candidate_faults, baseline_faults):
    if baseline_faults or (is_first_match_in_run and candidate_faults):
        return FaultAction.NEEDS_INVESTIGATION
    if candidate_faults:
        return FaultAction.REJECT_CANDIDATE
    return FaultAction.NONE


def decide_staged_gate(*, stage, summary, is_first_match_in_run, candidate_faults,
                       baseline_faults, resource_ratio_exceeded=False, modifies_existing_tests=False,
                       consecutive_ltc_h0_before=0, current_target_pairs=None,
                       stc_max_pairs=3000, ltc_extend_step_pairs=20000):
    if stage not in ("stc", "ltc"):
        raise ValueError(f"invalid stage: {stage}")
    fault = evaluate_faults(is_first_match_in_run=is_first_match_in_run,
                            candidate_faults=candidate_faults, baseline_faults=baseline_faults)
    if fault == FaultAction.NEEDS_INVESTIGATION:
        return GateDecision(GateAction.NEEDS_INVESTIGATION)
    if fault == FaultAction.REJECT_CANDIDATE:
        return GateDecision(GateAction.REJECT)
    if summary is None:
        return GateDecision(GateAction.RESUME_SAME_DIR)
    if stage == "stc":
        if summary.decision == "H1" or (summary.decision == "pending" and summary.pairs >= stc_max_pairs and summary.llr >= 0):
            return GateDecision(GateAction.ADVANCE_TO_LTC)
        if summary.decision == "H0" or summary.pairs >= stc_max_pairs:
            return GateDecision(GateAction.REJECT)
    elif summary.decision == "H1":
        if resource_ratio_exceeded or modifies_existing_tests:
            return GateDecision(GateAction.HOLD_FOR_USER)
        return GateDecision(GateAction.ADOPT)
    elif summary.decision == "H0":
        return GateDecision(GateAction.NEEDS_INVESTIGATION if consecutive_ltc_h0_before >= 2 else GateAction.REJECT)
    elif current_target_pairs is not None and summary.pairs >= current_target_pairs:
        return GateDecision(GateAction.EXTEND_LTC_PAIRS, current_target_pairs + ltc_extend_step_pairs)
    return GateDecision(GateAction.RESUME_SAME_DIR)


def compute_loop_concurrency(*, physical_cores):
    concurrency = physical_cores - 3
    if concurrency < 1:
        raise ValueError("at least four physical cores are required")
    return concurrency


def has_external_measurement_running(entries, *, own_pids, own_run_dir):
    for pid, command in entries:
        if pid in own_pids:
            continue
        try:
            args = shlex.split(command)
        except ValueError:
            args = command.split()
        for index, arg in enumerate(args):
            name = Path(arg).name
            tail = args[index + 1:]
            if name in ("match_runner", "spsa_runner") or (
                name == "minase" and (tail[:2] == ["match", "run"] or tail[:1] == ["spsa"])
            ):
                if own_run_dir is None or str(own_run_dir) not in tail:
                    return True
    return False


def render_measurement_markdown(*, title, purpose, command_line, gsprt, inspection, conclusion):
    manifest = inspection.manifest
    engines = {key: manifest[key] for key in ("candidate", "baseline")}
    environment = {key: value for key, value in manifest.items() if key not in engines}
    environment["invocations"] = inspection.invocations
    failures = ", ".join(f"{key}={value}" for key, value in asdict(gsprt.failures).items())
    return (
        f"# {title}\n\n## 目的\n\n{purpose}\n\n"
        f"## コマンドライン\n\n```console\n{command_line}\n```\n\n"
        f"## エンジン\n\n```json\n{json.dumps(engines, indent=2)}\n```\n\n"
        f"## 環境\n\n```json\n{json.dumps(environment, indent=2)}\n```\n\n"
        f"## 結果\n\n```text\nseed: {gsprt.seed}\n"
        f"pairs: {gsprt.pairs}, valid_pairs: {gsprt.valid_pairs}, discarded_pairs: {gsprt.discarded_pairs}\n"
        f"pentanomial: {list(gsprt.pentanomial)}\nllr: {gsprt.llr}\ndecision: {gsprt.decision}\n"
        f"engine_failures: {failures}\nactive wall time: {inspection.active_wall_time_seconds} s\n"
        f"```\n\n## 結論\n\n{conclusion}\n"
    )
