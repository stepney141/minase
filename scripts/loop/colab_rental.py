"""学習系列における Google Colab 借用機の CU 見積もり、セッション予約と継続、回収、および精算を行う。

主な仕様は次のとおりである（設計判断は
docs/adr/prioritize-colab-over-filtered-vast-offers-in-unattended-loop-training-and-verify-colab-endpoints-through-the-cli-client.md）。
- CU 見積もりと貸し手選択（estimate_colab_branch_cu、estimate_colab_session_cu、decide_training_backend）:
  1セッションの上限時間（既定8時間）から回収・停止の余裕（既定10分）と環境導入時間を引いた実行可能時間から1セッションで
  回るサイクル数を求め、分岐全体およびセッション単位の予約 CU を max_cu_per_hour で見積もる。未解決の Colab 意図または
  未精算予約がある間はどちらの貸し手も起動せず、それ以外では Colab の利用可能枠と実残高が分岐見積もり以上なら Colab を、
  不足または Colab 無効化時は vast.ai を選ぶ。
- 切り替えと停止の区別（record_colab_allocation_failure、run_colab_branch）: 同一の分岐投入の中で vast.ai への
  切り替え（switch_backend=True）を許すのは、まだ学習セッションを開始しておらず完了サイクル数も増えていない段階
  （can_switch_to_vast）に限る。予約前の CU・残高・残り時間不足では予約も Colab 無効化も行わずに抜け、予約前の CLI 版照合や
  状態照会の ColabError では colab_rental_disabled を記録して can_switch_to_vast に従い切り替え可否を返す。予約後の
  create_session で ColabAuthError または ColabAllocationRefused が返った場合は仮想機械がないため 0.0 CU で精算し、
  認証失敗または作業機の同一日付での3回連続割当拒否なら Colab を無効化して（切り替え可能なら分岐を queued に戻して）抜ける。
  一方、作成結果が不明なタイムアウト、アカウント不一致、他セッション混在、指定外 GPU や消費レート異常で停止未確認の場合、
  および unassign 後の endpoint 残存は、課金継続の恐れがあるため予約を残したまま needs_investigation で停止し切り替えない。
- セッション接続と精算（_prepare、_run_cycle、_settle、recover_colab_sessions）: scripts/colab/colab_ops.py を通じ、
  試行ごとの設定ファイル s<連番>.json を --config で渡す -s なしの SSH 中継と CLI 内部クライアントによる endpoint 単位の
  所有・停止確認を行う。通常終了時の精算額は借用直後の丸めなし消費レートを用いて rate_cu_per_hour * 稼働秒数 / 3600 で求め、
  残高の前後差は照合用に併記する（再起動時の recover_colab_sessions で owned endpoint の解除と残存割当0件を確認した際に、
  消費レート記録前または endpoint 未確定だった予約は予約額 amount_cu で精算する）。第1サイクルの実消費から見積もった分岐総 CU が
  事前見積もりを超えた場合は当該セッションを回収・精算して分岐を保留とし、1回の分岐投入あたり最大
  colab_max_sessions_per_branch（既定3）セッションまで継続し、直前セッションの完了サイクル数が0なら打ち切る。
"""
from datetime import datetime
import json
import math
import os
from pathlib import Path
import shlex
import subprocess
import tempfile
import time

from ..colab import colab_ops
from ..vast.zero import zero_vast


def estimate_colab_branch_cu(*, cycles_per_branch, profile, session_limit_hours, stop_margin_minutes):
    usable = session_limit_hours * 60 - stop_margin_minutes - profile["setup_minutes"]
    cycles_per_session = math.floor(usable / profile["cycle_minutes"])
    if cycles_per_session < 1:
        raise ValueError("Colab session cannot fit one cycle")
    sessions = math.ceil(cycles_per_branch / cycles_per_session)
    minutes = sessions * profile["setup_minutes"] + cycles_per_branch * profile["cycle_minutes"]
    return sessions, minutes / 60 * profile["max_cu_per_hour"]


def estimate_colab_session_cu(*, remaining_cycles, profile, session_limit_hours,
                              stop_margin_minutes, remaining_run_seconds=math.inf):
    minutes = profile["setup_minutes"] + remaining_cycles * profile["cycle_minutes"] + stop_margin_minutes
    hours = max(0, min(session_limit_hours, minutes / 60, remaining_run_seconds / 3600))
    return hours, hours * profile["max_cu_per_hour"]


def decide_training_backend(*, colab_budget_cu, colab_available_cu, colab_balance_cu, colab_branch_cu,
                            colab_disabled_reason, vast_budget_usd, vast_available_usd,
                            vast_min_quote_usd, vast_disabled_reason, has_unresolved_colab):
    if has_unresolved_colab:
        return None
    if (colab_budget_cu > 0 and not colab_disabled_reason
            and colab_branch_cu is not None and colab_balance_cu is not None
            and min(colab_available_cu, colab_balance_cu) >= colab_branch_cu):
        return "colab"
    if (vast_budget_usd > 0 and not vast_disabled_reason
            and vast_min_quote_usd is not None and vast_available_usd >= vast_min_quote_usd):
        return "vast"
    return None


def record_colab_allocation_failure(failures, *, local_date):
    count = failures.get(local_date, 0) + 1
    return {local_date: count}, count >= 3


def should_continue_colab_branch(*, completed_cycles, target_cycles, sessions_used, max_sessions,
                                 cycles_completed_in_last_session, next_session_cu,
                                 available_colab_cu, actual_balance_cu, remaining_run_seconds,
                                 min_session_seconds):
    for blocked, reason in (
        (completed_cycles >= target_cycles, "all cycles complete"),
        (sessions_used >= max_sessions, "Colab session limit reached"),
        (cycles_completed_in_last_session == 0, "Colab session made no progress"),
        (next_session_cu > available_colab_cu, "insufficient Colab CU"),
        (next_session_cu > actual_balance_cu, "insufficient Colab balance"),
        (remaining_run_seconds < min_session_seconds, "insufficient time before deadline"),
    ):
        if blocked:
            return False, reason
    return True, None


def compute_colab_actual_cu(*, rate_cu_per_hour, started_at, stopped_at):
    if stopped_at < started_at or rate_cu_per_hour < 0:
        raise ValueError("invalid Colab charge interval")
    return rate_cu_per_hour * (stopped_at - started_at) / 3600


def exceeds_colab_first_cycle_projection(*, setup_cu, first_cycle_cu, num_cycles, estimated_branch_cu):
    return setup_cu + first_cycle_cu * num_cycles > estimated_branch_cu


def branch_estimate(kind, gpu):
    return estimate_colab_branch_cu(
        cycles_per_branch=kind["cycles_per_branch"], profile=kind["colab_profiles"][gpu],
        session_limit_hours=kind["colab_session_limit_hours"],
        stop_margin_minutes=kind["colab_session_stop_margin_minutes"],
    )[1]


def _event(run_ledger, event_type, **fields):
    run_ledger.append(dict(event_type=event_type, **fields))


def _reject_path_symlinks(path, *, stop_at):
    current = Path(path)
    boundary = Path(stop_at)
    while True:
        if current.is_symlink():
            raise ValueError(f"unexpected symlink: {current}")
        if current == boundary or current.parent == current:
            break
        current = current.parent


def _settle(run_ledger, intent, snapshot, *, actual_cu_override=None):
    if snapshot.assignments or snapshot.consumption.assignments_count != 0:
        raise colab_ops.ColabStopUnconfirmedError("Colab assignments remain after unassign")
    reservation = intent["reservation_id"]
    reserved, settled = run_ledger._colab_budget_entries()
    if reservation in reserved and reservation not in settled:
        if actual_cu_override is not None:
            duration_charge = actual_cu_override
        else:
            rate = intent.get("rate_cu_per_hour")
            if rate is None or not math.isfinite(rate) or rate <= 0:
                raise colab_ops.ColabStopUnconfirmedError("missing Colab consumption rate for settlement")
            duration_charge = compute_colab_actual_cu(
                rate_cu_per_hour=rate,
                started_at=intent["started_at"],
                stopped_at=max(intent["started_at"], time.time()),
            )
        difference = (intent["balance_cu"] - snapshot.consumption.balance_cu
                      if "balance_cu" in intent else None)
        run_ledger.settle_colab_budget(reservation_id=reservation, actual_cu=duration_charge,
                                       balance_diff_cu=difference)
    _event(run_ledger, "colab_reconciled", reservation_id=reservation)


def recover_colab_sessions(*, run_name, run_ledger, notify, expected_account_email=None, salvage_fn=None):
    state = run_ledger.derive_state()
    intents = state.pending_colab_intents
    reserved, settled = run_ledger._colab_budget_entries()
    unsettled = reserved.keys() - settled.keys()
    if not intents and not unsettled:
        return True
    try:
        snapshot = colab_ops.query_state()
        if expected_account_email is not None and snapshot.account_email != expected_account_email:
            raise colab_ops.ColabError("Colab account changed")
        known = {}
        unresolved = []
        for key, intent in intents.items():
            if not colab_ops.is_run_colab_session_name(intent["session_name"], run_name):
                raise colab_ops.ColabError("invalid Colab session ownership")
            if intent["account_email"] != snapshot.account_email:
                raise colab_ops.ColabError("Colab account changed")
            if expected_account_email is not None and intent["account_email"] != expected_account_email:
                raise colab_ops.ColabError("Colab account changed")
            endpoint = intent.get("endpoint")
            if endpoint is None and intent.get("config_path"):
                endpoint = colab_ops.read_endpoint_from_config(Path(intent["config_path"]), intent["session_name"])
            if endpoint is None:
                unresolved.append(key)
            else:
                known[endpoint] = key

        # Always unassign known owned endpoints first even if unknown assignments also exist.
        active = {item.endpoint for item in snapshot.assignments}
        salvage_errors = {}
        for endpoint, key in known.items():
            intent = intents[key]
            if endpoint in active:
                try:
                    try:
                        if salvage_fn is not None:
                            salvage_fn(endpoint=endpoint, **{k: v for k, v in intent.items() if k != "endpoint"})
                        elif all(k in intent for k in ("config_path", "root", "directory", "label")):
                            _salvage(
                                config_path=Path(intent["config_path"]),
                                session_name=intent["session_name"],
                                root=Path(intent["root"]),
                                directory=Path(intent["directory"]),
                                label=intent["label"],
                                salvage_deadline=time.time() + 480,
                            )
                    except Exception as error:
                        salvage_errors[key] = str(error)
                finally:
                    snapshot = colab_ops.unassign_and_verify(
                        endpoint=endpoint, expected_account_email=intent["account_email"],
                    )

        unknown_reserved = unsettled - intents.keys()
        if snapshot.assignments or snapshot.consumption.assignments_count != 0 or unknown_reserved:
            raise colab_ops.ColabError("unowned Colab assignment or unresolved reservation")

        branches = state.training_branches
        for key in known.values():
            intent = intents[key]
            rate = intent.get("rate_cu_per_hour")
            override = None if (rate is not None and math.isfinite(rate) and rate > 0) else (
                reserved[key]["amount_cu"] if key in reserved else None
            )
            _settle(run_ledger, intent, snapshot, actual_cu_override=override)
            branch = branches.get(intent.get("branch_id"))
            if branch and branch.verdict == "renting":
                reason = (f"recovered interrupted Colab rental (salvage failed: {salvage_errors[key]})"
                          if key in salvage_errors else "recovered interrupted Colab rental")
                _event(run_ledger, "training_branch_updated", branch_id=branch.branch_id,
                       verdict="held", reason=reason)
        for key in unresolved:
            intent = intents[key]
            override = reserved[key]["amount_cu"] if key in reserved else None
            _settle(run_ledger, intent, snapshot, actual_cu_override=override)
            branch = branches.get(intent.get("branch_id"))
            if branch and branch.verdict == "renting":
                _event(run_ledger, "training_branch_updated", branch_id=branch.branch_id,
                       verdict="held", reason="recovered unresolved Colab creation intent")
        return True
    except Exception as error:
        notify(str(error))
        return False


def _ssh(config_path, session_name):
    return colab_ops.build_ssh_options(config_path, colab_ops.control_socket_path(session_name))


def _shell(config_path, session_name, command, timeout):
    return subprocess.run([*_ssh(config_path, session_name), "root@colab", command], check=True,
                          capture_output=True, text=True, stdin=subprocess.DEVNULL, timeout=timeout).stdout


def _wait_ssh(config_path, session_name, deadline):
    wait_until = min(deadline, time.time() + 180)
    while True:
        remaining = wait_until - time.time()
        if remaining <= 0:
            raise TimeoutError("Colab SSH readiness deadline reached")
        result = subprocess.run(
            [*_ssh(config_path, session_name), "root@colab", "true"],
            capture_output=True, text=True, stdin=subprocess.DEVNULL,
            timeout=min(30.0, remaining),
        )
        if result.returncode == 0:
            return
        if result.returncode != 255 or time.time() >= wait_until:
            detail = (result.stderr or result.stdout).strip()
            raise RuntimeError(f"Colab SSH failed (exit {result.returncode}): {detail}")
        time.sleep(min(10.0, max(0.0, wait_until - time.time())))


def _transfer(config_path, session_name, sources, destination, byte_count, *, options=(), time_left=math.inf):
    subprocess.run(["rsync", "-a", "-s", *options, "-e", shlex.join(_ssh(config_path, session_name)),
                    "--", *map(str, sources), str(destination)],
                   check=True, stdin=subprocess.DEVNULL, timeout=min(time_left, 120 + byte_count / 250_000))


def _prepare(*, repo, config_path, session_name, root, archive, kind, branch, gpu, label, cycle,
             deadline, profile, **_):
    def remaining():
        seconds = deadline - time.time()
        if seconds <= 0:
            raise TimeoutError("Colab setup deadline reached")
        return seconds

    _wait_ssh(config_path, session_name, deadline)
    inventory = colab_ops.validate_gpu_inventory(gpu, _shell(
        config_path, session_name, "nvidia-smi --query-gpu=name,memory.total --format=csv,noheader",
        min(60.0, remaining()),
    ))
    runtime = root / "src" / zero_vast.ORT_ARCHIVE
    setup = repo / "scripts/colab/colab-setup.sh"
    check = repo / "scripts/vast/zero/check_outputs.py"
    files = [archive, runtime, setup, check]
    _transfer(config_path, session_name, files, "root@colab:/content/",
              sum(zero_vast._size(p) for p in files), time_left=remaining())
    setup_timeout = min(remaining(), max(3600.0, profile["setup_minutes"] * 4 * 60))
    _shell(config_path, session_name,
           shlex.join(["bash", f"/content/{setup.name}", f"/content/{archive.name}",
                       f"/content/{runtime.name}"]) + " > /content/setup.log 2>&1",
           setup_timeout)
    base = kind["base_cycles_dir"]
    parent_series = base if cycle == kind["branch_from"] + 1 else label
    parent = Path(parent_series) / f"cycle-{cycle - 1:04d}"
    net = parent / "train/model.onnx"
    reference = parent / "check/pytorch.json"
    files = [root / net, root / reference, root / parent / "train/checkpoint.pt"]
    replay = zero_vast.branch_replay_upload_files(
        root, base_cycles_dir=base, cycles_dir=label, branch_from=kind["branch_from"],
        start_cycle=cycle, replay_buffer_games=branch.settings["replay_buffer_games"],
    )
    files.extend(replay)
    files.extend(path.parent / "summary.json" for path in replay if path.is_relative_to(root / label))
    unique_files = list(dict.fromkeys(files))
    for path in unique_files:
        _reject_path_symlinks(path, stop_at=root)
        zero_vast._size(path)
    with tempfile.NamedTemporaryFile() as manifest:
        manifest.write(b"".join(os.fsencode(path.relative_to(root)) + b"\0" for path in unique_files))
        manifest.flush()
        _transfer(config_path, session_name, [f"{root}/"], "root@colab:/content/az/",
                  sum(zero_vast._size(path) for path in unique_files),
                  options=("--from0", "--files-from", manifest.name), time_left=remaining())
    _shell(config_path, session_name, "source /content/src/tools/train/zero/env.sh && " + shlex.join([
        "python3", "/content/check_outputs.py", "--source-root", "/content/src",
        "--net", f"/content/az/{net}", "--reference", f"/content/az/{reference}",
        "--out", f"/content/az/{label}-precheck", "--nn-cp-per-logit", str(branch.settings["nn_cp_per_logit"]),
    ]), remaining())
    return inventory


def _run_cycle(*, repo, root, directory, config_path, session_name, label, cycle, kind,
               branch, harness, commit, deadline, profile, **_):
    options = dict(root=root, minase=harness, cycles_dir=label, base_cycles_dir=kind["base_cycles_dir"],
                   machine="colab", session=session_name, colab_config=config_path,
                   generation_commit=commit, trainer_commit=commit, first_cycle=cycle, last_cycle=cycle,
                   deadline=datetime.fromtimestamp(deadline).astimezone().isoformat(),
                   branch_from=kind["branch_from"], generation_seed_offset=branch.generation_seed_offset,
                   train_seed_base=branch.train_seed_base, poll_seconds=60, cycle_minutes=profile["cycle_minutes"],
                   cycle_cu=profile["cycle_minutes"] / 60 * profile["max_cu_per_hour"]) | branch.settings
    command = ["compute", "uv", "run", "--project", str(repo / "tools/train/zero"), "--frozen", "--no-sync",
               "python", "-m", "minase_zero", "run-cycles"]
    for key, value in options.items():
        command.extend(("--" + key.replace("_", "-"), str(value)))
    if deadline - time.time() < profile["cycle_minutes"] * 60:
        return False, "deadline"
    log_path = directory / f"cycle-{cycle:04d}.log"
    with log_path.open("ab") as log:
        subprocess.run(command, cwd=repo / "tools/train/zero", stdin=subprocess.DEVNULL, stdout=log,
                       stderr=subprocess.STDOUT, check=True, timeout=max(1, deadline - time.time()))
    if _cycle_output(root, label, cycle) is not None:
        return True, None
    tail = log_path.read_text(encoding="utf-8", errors="replace")[-4096:]
    if "deadline does not allow another cycle" in tail:
        return False, "deadline"
    if "balance does not allow another cycle" in tail:
        return False, "insufficient Colab balance"
    return False, f"cycle {cycle} did not complete"


def _salvage(*, config_path, session_name, root, directory, label, salvage_deadline=None, **_):
    end = (time.time() + 480) if salvage_deadline is None else salvage_deadline

    def remaining():
        seconds = end - time.time()
        if seconds <= 0:
            raise TimeoutError("Colab salvage deadline reached")
        return seconds

    script = """
import hashlib, json, pathlib, re, sys
root = pathlib.Path('/content/az')
files = {}
for name in sys.argv[1:]:
    base = root / name
    if base.is_symlink():
        raise ValueError('symlink in Colab output')
    if not base.is_dir():
        continue
    for path in base.rglob('*'):
        if path.is_symlink():
            raise ValueError('symlink in Colab output')
        if not path.is_file():
            continue
        if path.suffix == '.pid' and not path.with_suffix('.exit').exists():
            pid = path.read_text().strip()
            if not re.fullmatch('[1-9][0-9]*', pid):
                raise ValueError('invalid PID in ' + str(path))
            try:
                state = pathlib.Path('/proc/' + pid + '/stat').read_text().rsplit(')', 1)[1].split()[0]
            except FileNotFoundError:
                pass
            else:
                if state not in ('Z', 'X'):
                    raise RuntimeError('remote job still active: ' + str(path))
        if 'trt-cache' not in path.parts:
            with path.open('rb') as stream:
                files[str(path.relative_to(root))] = (path.stat().st_size, hashlib.file_digest(stream, 'sha256').hexdigest())
print(json.dumps(files))
"""
    allowed_roots = {label, f"{label}-precheck"}
    files = json.loads(_shell(config_path, session_name, shlex.join(
        ["python3", "-c", script, label, f"{label}-precheck"]), min(remaining(), 300.0)))
    output = directory / "salvage"
    pending = {}
    for name, (size, digest) in files.items():
        relative = zero_vast._relative(name)
        if relative.parts[0] not in allowed_roots:
            raise ValueError(f"unexpected Colab salvage path: {name}")
        if not any(path.is_file() and zero_vast._digest(path) == digest
                   for path in (root / relative, output / relative)):
            pending[name] = (size, digest)
    if not pending:
        return
    _reject_path_symlinks(output, stop_at=directory)
    output.mkdir(parents=True, exist_ok=True)
    with tempfile.NamedTemporaryFile() as manifest, tempfile.TemporaryDirectory(dir=output) as temp:
        manifest.write(b"".join(os.fsencode(name) + b"\0" for name in pending))
        manifest.flush()
        _transfer(config_path, session_name, ["root@colab:/content/az/"], temp,
                  sum(size for size, _ in pending.values()),
                  options=("--from0", "--files-from", manifest.name), time_left=remaining())
        zero_vast._reject_symlinks(Path(temp))
        for name, (_, digest) in pending.items():
            if zero_vast._digest(Path(temp) / name) != digest:
                raise ValueError(f"Colab salvage SHA-256 mismatch: {name}")
        for name in pending:
            target = output / name
            _reject_path_symlinks(target.parent, stop_at=output)
            target.parent.mkdir(parents=True, exist_ok=True)
            if target.is_symlink():
                raise ValueError(f"unexpected symlink at salvage destination: {target}")
            (Path(temp) / name).replace(target)


def _cycle_output(root, label, cycle):
    path = root / label / f"cycle-{cycle:04d}"
    ledger_path = root / f"{label}.jsonl"
    if not ledger_path.exists() or not any(
        row["cycle"] == cycle and row["machine"]["kind"] == "colab"
        for row in map(json.loads, ledger_path.read_text().splitlines())
    ):
        return None
    for name in ("train/model.onnx", "train/summary.json", "check/pytorch.json", "selfplay/summary.json"):
        zero_vast._size(path / name)
    return path / "train/model.onnx"


def _poll_consumption_rate(*, endpoint, expected_account_email, deadline):
    poll_until = min(deadline, time.time() + 60.0)
    while True:
        current = colab_ops.query_state()
        if (current.account_email != expected_account_email
                or {item.endpoint for item in current.assignments} != {endpoint}
                or current.consumption.assignments_count != 1):
            return current, None, True
        rate = current.consumption.rate_cu_per_hour
        if math.isfinite(rate) and rate > 0:
            return current, rate, False
        if time.time() >= poll_until:
            return current, rate, False
        time.sleep(min(5.0, max(0.0, poll_until - time.time())))


def run_colab_branch(*, repo, root, directory, run_name, commit, kind, branch, gpu, run_ledger,
                     run_colab_budget_cu, harness, record, notify, run_deadline, may_continue,
                     expected_account_email=None, prepare_session_fn=None, run_cycle_fn=None,
                     salvage_fn=None):
    from .training import BranchRunResult

    prepare = _prepare if prepare_session_fn is None else prepare_session_fn
    run_cycle = _run_cycle if run_cycle_fn is None else run_cycle_fn
    salvage = _salvage if salvage_fn is None else salvage_fn
    label = zero_vast.branch_label(run_name, branch.branch_id)
    target = kind["cycles_per_branch"]
    first = kind["branch_from"] + 1
    initial_completed = zero_vast.completed_branch_cycles(
        root, label, first_cycle=first, cycles_per_branch=target,
        expected_commit=commit, expected_base_cycles_dir=kind["base_cycles_dir"],
        expected_branch_from=kind["branch_from"], expected_generation_seed_offset=branch.generation_seed_offset,
        expected_train_seed_base=branch.train_seed_base, expected_settings=branch.settings,
    )
    completed = initial_completed
    if completed == target:
        final = root / label / f"cycle-{first + target - 1:04d}/train/model.onnx"
        return BranchRunResult(completed, True, str(final), 0.0, True, None, "colab", gpu)
    profile = kind["colab_profiles"][gpu]
    limit = kind["colab_session_limit_hours"]
    margin = kind["colab_session_stop_margin_minutes"]
    min_session_seconds = (profile["setup_minutes"] + profile["cycle_minutes"] + margin) * 60
    directory.mkdir(parents=True, exist_ok=True)
    zero_vast.verify_parent_reference(root / kind["base_cycles_dir"], expected_last_cycle=first - 1)
    archive = zero_vast.ensure_source_archive(repo_root=repo, alphazero_root=root, commit=commit)
    branch_cu_estimate = estimate_colab_branch_cu(
        cycles_per_branch=target - initial_completed, profile=profile,
        session_limit_hours=limit, stop_margin_minutes=margin,
    )[1]
    final = None
    spent = 0.0
    reason = None
    cleaned = True
    switch = False
    learning_sessions = 0

    def can_switch_to_vast():
        return learning_sessions == 0 and completed == initial_completed
    attempt_index = run_ledger.next_colab_attempt_index(run_name, branch.branch_id) - 1
    while learning_sessions < kind["colab_max_sessions_per_branch"]:
        if not may_continue():
            reason = "Colab branch interrupted"
            break
        attempt_index += 1
        session_index = learning_sessions + 1
        session_name = colab_ops.colab_session_name(run_name, branch.branch_id, attempt_index)
        reservation = f"{run_name}:{branch.branch_id}:s{attempt_index}"
        config_path = directory / f"s{attempt_index}.json"
        try:
            colab_ops.check_cli_version()
            before = colab_ops.query_state()
        except colab_ops.ColabError as error:
            reason = str(error)
            _event(run_ledger, "colab_rental_disabled", reason=reason)
            notify(reason)
            switch = can_switch_to_vast()
            break
        if expected_account_email is not None and before.account_email != expected_account_email:
            cleaned, reason = False, "Colab account changed"
            break
        if before.assignments or before.consumption.assignments_count != 0:
            cleaned, reason = False, "Colab account has an existing assignment"
            break
        now = time.time()
        hours, cu = estimate_colab_session_cu(
            remaining_cycles=target - completed, profile=profile, session_limit_hours=limit,
            stop_margin_minutes=margin, remaining_run_seconds=run_deadline - now,
        )
        available = run_ledger.colab_budget_summary(run_colab_budget_cu)["available_cu"]
        if cu > min(available, before.consumption.balance_cu) or hours * 3600 < min_session_seconds:
            reason = "insufficient Colab CU or time for a session"
            switch = can_switch_to_vast()
            break
        intent = dict(reservation_id=reservation, branch_id=branch.branch_id, session_name=session_name,
                      gpu=gpu, account_email=before.account_email, balance_cu=before.consumption.balance_cu,
                      config_path=str(config_path), root=str(root), directory=str(directory), label=label,
                      started_at=now, rate_cu_per_hour=None)
        _event(run_ledger, "intent_colab_create", **intent, amount_cu=cu)
        _event(run_ledger, "training_branch_updated", branch_id=branch.branch_id, verdict="renting")
        run_ledger.reserve_colab_budget(reservation_id=reservation, amount_cu=cu,
                                        run_budget_cu=run_colab_budget_cu, branch_id=branch.branch_id,
                                        session_name=session_name, gpu=gpu)
        try:
            endpoint = colab_ops.create_session(config_path=config_path, session_name=session_name, gpu=gpu,
                                                 expected_account_email=before.account_email)
        except (colab_ops.ColabAllocationRefused, colab_ops.ColabAuthError) as error:
            reason = str(error)
            run_ledger.settle_colab_budget(reservation_id=reservation, actual_cu=0.0)
            _event(run_ledger, "colab_reconciled", reservation_id=reservation)
            if isinstance(error, colab_ops.ColabAuthError):
                _event(run_ledger, "colab_rental_disabled", reason=reason)
                notify(reason)
                switch = can_switch_to_vast()
                if switch:
                    _event(run_ledger, "training_branch_updated", branch_id=branch.branch_id, verdict="queued")
                break
            disabled = _record_allocation(run_ledger, False, notify)
            if disabled:
                switch = can_switch_to_vast()
                if switch:
                    _event(run_ledger, "training_branch_updated", branch_id=branch.branch_id, verdict="queued")
                break
            continue
        except colab_ops.ColabAmbiguousCreateError as error:
            cleaned, reason = False, str(error)
            break
        charge_deadline = now + hours * 3600
        work_deadline = min(charge_deadline - margin * 60, run_deadline - margin * 60)
        salvage_deadline = charge_deadline - 120
        kwargs = dict(repo=repo, root=root, directory=directory, archive=archive, kind=kind,
                      branch=branch, gpu=gpu, label=label, deadline=work_deadline,
                      salvage_deadline=salvage_deadline, profile=profile,
                      config_path=config_path, endpoint=endpoint, session_index=session_index,
                      session_name=session_name, harness=harness, commit=commit)
        session_start = completed
        gpu_mismatched = False
        keep_unsettled = False
        after = None
        try:
            intent["endpoint"] = endpoint
            _event(run_ledger, "colab_session_created", **intent)
            _, rate, mismatch = _poll_consumption_rate(
                endpoint=endpoint, expected_account_email=before.account_email, deadline=work_deadline,
            )
            if mismatch:
                keep_unsettled = True
                raise colab_ops.ColabError("Colab assignment or account changed")
            if rate is None or not math.isfinite(rate) or rate <= 0:
                keep_unsettled = True
                raise colab_ops.ColabError(f"invalid Colab consumption rate: {rate}")
            intent["rate_cu_per_hour"] = rate
            _event(run_ledger, "colab_session_created", **intent)
            if rate > profile["max_cu_per_hour"]:
                raise colab_ops.ColabError(
                    f"Colab consumption rate {rate} exceeds limit {profile['max_cu_per_hour']}"
                )
            gpu_name, _ = prepare(cycle=first + completed, **kwargs)
            _record_allocation(run_ledger, True, notify)
            learning_sessions += 1
            record(dict(backend="colab", gpu=gpu, gpu_name=gpu_name, endpoint=endpoint,
                        label=label, reservation_id=reservation))
            setup_finished_at = time.time()
            setup_cu = compute_colab_actual_cu(rate_cu_per_hour=rate, started_at=now, stopped_at=setup_finished_at)
            reason = None
            while completed < target and may_continue():
                cycle = first + completed
                cycle_started_at = time.time()
                ok, reason = run_cycle(cycle=cycle, **kwargs)
                final = _cycle_output(root, label, cycle) if ok else None
                if final is None:
                    reason = reason or f"cycle {cycle} did not complete"
                    break
                completed += 1
                if cycle == first + initial_completed and completed < target:
                    first_cycle_cu = compute_colab_actual_cu(
                        rate_cu_per_hour=rate, started_at=cycle_started_at, stopped_at=time.time(),
                    )
                    if exceeds_colab_first_cycle_projection(
                        setup_cu=setup_cu, first_cycle_cu=first_cycle_cu,
                        num_cycles=target - initial_completed, estimated_branch_cu=branch_cu_estimate,
                    ):
                        reason = "first-cycle CU projects above branch estimate"
                        break
        except colab_ops.ColabGpuMismatchError as error:
            gpu_mismatched = True
            reason = str(error)
        except Exception as error:
            reason = str(error)
        finally:
            try:
                try:
                    if not gpu_mismatched and not keep_unsettled:
                        salvage(**kwargs)
                except Exception as error:
                    reason = f"Colab salvage failed: {error}"
                finally:
                    after = colab_ops.unassign_and_verify(
                        endpoint=endpoint, expected_account_email=before.account_email,
                    )
                if keep_unsettled:
                    cleaned = False
                else:
                    _settle(run_ledger, intent, after)
                    spent = run_ledger._colab_budget_entries()[1][reservation]["actual_cu"] + spent
            except Exception as error:
                cleaned, reason = False, f"Colab stop or settlement unconfirmed: {error}"
        if not cleaned:
            break
        if gpu_mismatched:
            disabled = _record_allocation(run_ledger, False, notify)
            if disabled:
                switch = can_switch_to_vast()
                if switch:
                    _event(run_ledger, "training_branch_updated", branch_id=branch.branch_id, verdict="queued")
                break
            continue
        if completed == target or reason != "deadline":
            break
        next_now = time.time()
        _, next_cu = estimate_colab_session_cu(
            remaining_cycles=target - completed, profile=profile, session_limit_hours=limit,
            stop_margin_minutes=margin, remaining_run_seconds=run_deadline - next_now,
        )
        cont, cont_reason = should_continue_colab_branch(
            completed_cycles=completed, target_cycles=target,
            sessions_used=learning_sessions, max_sessions=kind["colab_max_sessions_per_branch"],
            cycles_completed_in_last_session=completed - session_start,
            next_session_cu=next_cu,
            available_colab_cu=run_ledger.colab_budget_summary(run_colab_budget_cu)["available_cu"],
            actual_balance_cu=after.consumption.balance_cu,
            remaining_run_seconds=run_deadline - next_now,
            min_session_seconds=min_session_seconds,
        )
        if not cont:
            reason = cont_reason
            break
    if reason and not cleaned:
        notify(reason)
    cycles_complete = completed == target
    return BranchRunResult(completed, cycles_complete, str(final) if cycles_complete else None,
                           spent if cleaned else None, cleaned, reason, "colab", gpu,
                           needs_investigation=not cleaned, switch_backend=switch)


def _record_allocation(run_ledger, success, notify):
    today = datetime.now().date().isoformat()
    failures = {}
    for event in run_ledger.read_events():
        if event["event_type"] == "colab_allocation_result":
            failures = event["failures"]
    failures, disabled = ({}, False) if success else record_colab_allocation_failure(failures, local_date=today)
    _event(run_ledger, "colab_allocation_result", failures=failures)
    if disabled:
        reason = "three consecutive Colab allocation failures today"
        _event(run_ledger, "colab_rental_disabled", reason=reason)
        notify(reason)
    return disabled
