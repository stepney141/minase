"""改良案を作る非対話の omp セッションを組み立て、実行し、出力と費用を検証する。

セッションは測定をまたいで待機させず、1回の起動で改良案の作成または枯渇・判断待ちの申告だけを行って終了する
（設計判断は docs/adr/drive-the-unattended-improvement-loop-from-an-external-runner-with-stateless-proposal-sessions.md）。
- 起動方式（run_omp_session）: systemd-run --user --scope --slice=compute.slice の下で omp -p --auto-approve を
  起動し、コマンドライン長の上限を避けるためプロンプトは prompt.txt から標準入力で渡す。出力形式はコード種別では
  output_schema.json、学習系列では training_output_schema.json で拘束する。--max-time と --max-cost に加え、
  hard_timeout（既定は max_time + 30 秒、runner からの呼び出し時は残り実行時間や期限までの残り秒数との最小値）と
  終了時の scope 強制停止（stop_scope）で残存子プロセスを防ぐ。
- 最小プロンプト（build_session_prompt、build_training_session_prompt）: 改善の種別、変更してよいパス（コード種別）、
  台帳の要約、観点一覧（scripts/loop/perspectives.md）、および終わり方の5要素だけを渡す。学習系列の台帳要約
  （summarize_training_branches_for_prompt）では、プロンプト肥大化を防ぐため各評価段階の pairs 個票と
  rental.offer の生データを除く。
- 出力の検証（parse_session_output、parse_training_session_output）: 両関数とも重複 JSON キーを拒否し、数値設定を
  受ける学習系列では JSON 構文解析時に NaN/Infinity も拒否する（コード種別は文字列・辞書・null 型以外の値を型検査で拒否）。
  outcome は submit、exhausted、needs_user の3値とし、submit では VALID_PERSPECTIVES（"1"〜"6" または
  "該当なし"）、空でない claim、および3欄そろった diagnosis（condition、observed、reason）を必須とする。
  学習系列の submit は 1 本以上 max_branches_per_session 以下の分岐設定差分を返し、control_settings に重ねた結果が
  kinds.validate_training_settings を通ることを確かめる。種別に収まらない着想は任意の out_of_scope_ideas で受ける。
- 費用の集計（_session_cost、recover_session_cost）: session_dir 配下の JSONL から assistant メッセージおよび
  model_usage 行の usage.cost.total を合算する。正常終了または有効な出力があるのに費用記録が欠落・破損している場合は
  cost_verified=False として呼び出し側で調査待ちにする。
"""

from contextlib import suppress
from dataclasses import asdict, dataclass
import json
import os
from pathlib import Path
import re
import signal
import subprocess
import time
from uuid import uuid4

if __package__:
    from .ledger import Diagnosis, _amount
else:
    from ledger import Diagnosis, _amount


class SessionOutputError(ValueError):
    pass


VALID_PERSPECTIVES = ("1", "2", "3", "4", "5", "6", "該当なし")


@dataclass(frozen=True)
class SessionOutput:
    outcome: str
    parent_proposal_id: str | None
    perspective: str | None
    claim: str | None
    diagnosis: Diagnosis | None
    reason: str | None
    out_of_scope_ideas: str | None


def _unique_object(pairs):
    result = dict(pairs)
    if len(result) != len(pairs):
        raise SessionOutputError("duplicate JSON key")
    return result


def _nonblank(value):
    return isinstance(value, str) and bool(value.strip())


def parse_session_output(stdout):
    try:
        data = json.loads(stdout, object_pairs_hook=_unique_object)
    except (ValueError, TypeError, RecursionError) as error:
        raise SessionOutputError("invalid session JSON") from error
    if isinstance(data, dict):
        data.setdefault("out_of_scope_ideas", None)
    if not isinstance(data, dict) or data.keys() != SessionOutput.__dataclass_fields__.keys():
        raise SessionOutputError("invalid session output fields")
    outcome = data["outcome"]
    if outcome == "submit":
        parent = data["parent_proposal_id"]
        if parent is not None and (
            not isinstance(parent, str)
            or not re.fullmatch(r"(?:[A-Za-z0-9][A-Za-z0-9_-]*:)?p[0-9]+", parent)
        ):
            raise SessionOutputError("invalid parent_proposal_id")
        if data["perspective"] not in VALID_PERSPECTIVES:
            raise SessionOutputError("invalid perspective")
        diagnosis = data["diagnosis"]
        if (
            not _nonblank(data["claim"]) or not isinstance(diagnosis, dict)
            or diagnosis.keys() != {"condition", "observed", "reason"}
            or not all(map(_nonblank, diagnosis.values()))
        ):
            raise SessionOutputError("submit requires a claim and complete diagnosis")
        data["diagnosis"] = Diagnosis(**diagnosis)
        if data["reason"] is not None and not isinstance(data["reason"], str):
            raise SessionOutputError("invalid reason")
    elif outcome in ("exhausted", "needs_user"):
        if not _nonblank(data["reason"]) or any(
            data[key] is not None for key in ("parent_proposal_id", "perspective", "claim", "diagnosis")
        ):
            raise SessionOutputError(f"invalid fields for {outcome}")
    else:
        raise SessionOutputError("invalid outcome")
    ideas = data["out_of_scope_ideas"]
    if ideas is not None:
        if not isinstance(ideas, str):
            raise SessionOutputError("invalid out_of_scope_ideas")
        data["out_of_scope_ideas"] = ideas.strip() or None
    return SessionOutput(**data)


def summarize_ledger_for_prompt(state, *, kind_name):
    return "\n".join(
        f"{item.proposal_id} [{item.status}] {item.claim}"
        + (f" ({item.reason})" if item.reason else "")
        for item in state.proposals.values() if item.kind == kind_name
    ) or "この種別の改良案はまだありません。"


def build_session_prompt(*, kind, ledger_summary, perspectives_text):
    return f"""## 改善の種別
{kind.name} ({kind.strategy})
許可するコミット件名の種類: {', '.join(kind.commit_types)}

## 変更してよいパス
allowed_paths: {', '.join(kind.allowed_paths)}
excluded_paths: {', '.join(kind.excluded_paths)}
forbid_time_params_in: {', '.join(kind.forbid_time_params_in)} では時間に関わるパラメータを変更しない。

## 台帳の要約
{ledger_summary}

## 観点一覧
{perspectives_text}
## 終わり方
submit: 現在の親の直後に1コミットだけ作る。発案の観点を番号または「該当なし」で返し、採否の測定に近い条件での発動回数を診断に含める。
exhausted: 改良案が尽きた理由を返す。コミットは作らない。
needs_user: 利用者の判断が必要な理由を返す。コミットは作らない。
種別に収まらない着想は out_of_scope_ideas に記入できる。省略するときは null を返す。
"""


@dataclass(frozen=True)
class SessionResult:
    output: SessionOutput | None
    cost_usd: float
    failure: Exception | None = None
    cost_verified: bool = True


def _reject_json_constant(value):
    raise ValueError(f"invalid JSON constant: {value}")


def _session_cost(directory, *, require_records):
    total = 0.0
    cost_records = 0
    verified = True
    for path in directory.rglob("*.jsonl"):
        for line in path.read_bytes().splitlines():
            try:
                row = json.loads(line, parse_constant=_reject_json_constant)
                if not isinstance(row, dict):
                    raise ValueError("expected a JSON object")
                if row.get("type") == "message":
                    entry = row["message"]
                    if entry["role"] != "assistant":
                        continue
                elif row.get("type") == "model_usage":
                    entry = row
                else:
                    continue
                cost = _amount(entry["usage"]["cost"]["total"])
            except (ValueError, KeyError, TypeError, OverflowError):
                verified = False
            else:
                total += cost
                cost_records += 1
    return total, verified and (cost_records > 0 or not require_records)


def _read_output(path):
    return parse_session_output(path.read_text(encoding="utf-8"))


def recover_session_cost(directory):
    require_records = (directory / "exit-zero").exists()
    try:
        _read_output(directory / "stdout.txt")
    except (FileNotFoundError, UnicodeDecodeError, SessionOutputError):
        pass
    else:
        require_records = True
    return _session_cost(directory, require_records=require_records)


def stop_scope(scope):
    command = ["systemctl", "--user"]
    env = os.environ
    subprocess.run(
        [*command, "kill", "--kill-who=all", "-s", "SIGKILL", scope],
        env=env, capture_output=True,
    )
    stopped = subprocess.run([*command, "stop", scope], env=env, capture_output=True)
    if stopped.returncode and b"not loaded" not in stopped.stderr:
        stopped.check_returncode()


class SessionInterrupted(RuntimeError):
    pass


def session_time_limit_reached(remaining_seconds):
    """Return whether the session has used all its allowed time."""
    return remaining_seconds <= 0


def run_omp_session(*, worktree, session_dir, prompt, max_time, max_cost, scope=None, hard_timeout=None, training_kind=None):
    scope = scope or f"minase-loop-{uuid4().hex}.scope"
    schema = Path(__file__).resolve().with_name(
        "output_schema.json" if training_kind is None else "training_output_schema.json"
    )
    session_dir.mkdir(parents=True)
    prompt_path = session_dir / "prompt.txt"
    prompt_path.write_text(prompt, encoding="utf-8")
    command = [
        "systemd-run", "--user", "--scope", "--slice=compute.slice", f"--unit={scope}",
        "--", "omp", "-p", "--auto-approve", "--cwd", str(worktree),
        "--session-dir", str(session_dir), "--output-schema", str(schema),
        "--max-time", str(max_time), "--max-cost", str(max_cost),
    ]
    stdout_path = session_dir / "stdout.txt"
    stderr_path = session_dir / "stderr.txt"
    failure = None
    stopping = False

    def request_stop(_signum, _frame):
        nonlocal stopping
        stopping = True

    timeout = max_time + 30 if hard_timeout is None else hard_timeout
    deadline = time.monotonic() + timeout
    previous = signal.signal(signal.SIGTERM, request_stop)
    try:
        with prompt_path.open("rb") as stdin, stdout_path.open("wb") as stdout, stderr_path.open("wb") as stderr:
            try:
                process = subprocess.Popen(
                    command, cwd=worktree, stdin=stdin,
                    env=os.environ,
                    stdout=stdout, stderr=stderr, start_new_session=True,
                )
            except OSError as error:
                return SessionResult(None, 0.0, error)
            try:
                while not stopping:
                    remaining = deadline - time.monotonic()
                    if session_time_limit_reached(remaining):
                        failure = TimeoutError(f"omp did not exit within {timeout} seconds")
                        break
                    try:
                        process.wait(timeout=min(remaining, 0.25))
                        if process.returncode == 0:
                            (session_dir / "exit-zero").touch()
                        break
                    except subprocess.TimeoutExpired:
                        continue
            finally:
                if process.returncode is None:
                    with suppress(ProcessLookupError):
                        os.killpg(process.pid, signal.SIGKILL)
                    process.wait()
                stop_scope(scope)
        if stopping:
            failure = SessionInterrupted("omp session interrupted by SIGTERM")
        if failure is None:
            if process.returncode:
                with stderr_path.open("rb") as stderr:
                    stderr.seek(max(0, stderr_path.stat().st_size - 4096))
                    tail = stderr.read().decode(errors="replace").strip()
                failure = RuntimeError(f"omp exited with status {process.returncode}: {tail}")
        output = None
        try:
            output = (_read_output(stdout_path) if training_kind is None else parse_training_session_output(
                stdout_path.read_text(encoding="utf-8"), kind=training_kind,
            ))
        except (UnicodeDecodeError, SessionOutputError) as error:
            if failure is None:
                failure = error
        cost, verified = _session_cost(
            session_dir, require_records=process.returncode == 0 or output is not None,
        )
        return SessionResult(output if failure is None else None, cost, failure, verified)
    finally:
        signal.signal(signal.SIGTERM, previous)


class OmpSessionRunner:
    __call__ = staticmethod(run_omp_session)


@dataclass(frozen=True)
class TrainingSubmission:
    perspective: str
    claim: str
    diagnosis: Diagnosis
    settings: dict


@dataclass(frozen=True)
class TrainingSessionOutput:
    outcome: str
    branches: tuple[TrainingSubmission, ...]
    reason: str | None
    out_of_scope_ideas: str | None


def parse_training_session_output(stdout, *, kind):
    if __package__:
        from .kinds import TRAINING_TUNABLES, validate_training_settings
    else:
        from kinds import TRAINING_TUNABLES, validate_training_settings

    try:
        data = json.loads(stdout, object_pairs_hook=_unique_object, parse_constant=_reject_json_constant)
        if not isinstance(data, dict) or data.keys() - TrainingSessionOutput.__dataclass_fields__.keys():
            raise ValueError("invalid training session fields")
        outcome = data["outcome"]
        branches = data["branches"]
        reason = data.get("reason")
        ideas = data.get("out_of_scope_ideas")
        if any(value is not None and not isinstance(value, str) for value in (reason, ideas)):
            raise ValueError("invalid reason or out-of-scope ideas")
        parsed = []
        if outcome == "submit":
            if not isinstance(branches, list) or not 1 <= len(branches) <= kind.settings["max_branches_per_session"]:
                raise ValueError("invalid number of training branches")
            for branch in branches:
                if not isinstance(branch, dict) or branch.keys() != TrainingSubmission.__dataclass_fields__.keys():
                    raise ValueError("invalid training branch fields")
                if branch["perspective"] not in VALID_PERSPECTIVES or not _nonblank(branch["claim"]):
                    raise ValueError("training branch requires a perspective and claim")
                diagnosis = branch["diagnosis"]
                if (not isinstance(diagnosis, dict) or diagnosis.keys() != Diagnosis.__dataclass_fields__.keys()
                        or not all(map(_nonblank, diagnosis.values()))):
                    raise ValueError("training branch requires a complete diagnosis")
                settings = branch["settings"]
                if not isinstance(settings, dict) or settings.keys() - TRAINING_TUNABLES:
                    raise ValueError("invalid training setting overrides")
                validate_training_settings(kind.settings["control_settings"] | settings)
                parsed.append(TrainingSubmission(branch["perspective"], branch["claim"], Diagnosis(**diagnosis), settings))
        elif outcome not in ("exhausted", "needs_user") or branches not in ([], None) or not _nonblank(reason):
            raise ValueError("invalid training session outcome")
        return TrainingSessionOutput(outcome, tuple(parsed), reason, ideas)
    except (ValueError, KeyError, TypeError, OverflowError, RecursionError) as error:
        raise SessionOutputError(str(error)) from error


def _summarize_eval_stage(stage):
    if stage is None:
        return None
    if not isinstance(stage, dict):
        raise TypeError(f"expected evaluation stage dict or None, got {type(stage).__name__}")
    result = dict(stage)
    summary = result.get("summary")
    if summary is not None:
        if not isinstance(summary, dict):
            raise TypeError(f"expected evaluation summary dict, got {type(summary).__name__}")
        result["summary"] = {key: value for key, value in summary.items() if key != "pairs"}
    return result


def summarize_training_branches_for_prompt(state):
    summarized = {}
    for key, branch in state.training_branches.items():
        entry = asdict(branch)
        entry["screening"] = _summarize_eval_stage(entry["screening"])
        entry["ranking"] = _summarize_eval_stage(entry["ranking"])
        rental = entry["rental"]
        if not isinstance(rental, dict):
            raise TypeError(f"expected rental dict, got {type(rental).__name__}")
        entry["rental"] = {k: v for k, v in rental.items() if k != "offer"}
        summarized[key] = entry
    return json.dumps(summarized, ensure_ascii=False)


def build_training_session_prompt(*, kind, ledger_summary, perspectives_text):
    return f"""学習系列の設定案を最大{kind.settings['max_branches_per_session']}本提出してください。
コードやファイルを変更せず、観点、主張、条件・観測・理由を添えて設定の差分を返してください。
対照の設定は {json.dumps(kind.settings['control_settings'], ensure_ascii=False)} です。

{ledger_summary}

{perspectives_text}

設定案を提出するときは submit、案が尽きたときは exhausted、判断が必要なときは needs_user を返してください。
"""
