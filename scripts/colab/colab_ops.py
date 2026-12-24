"""Noninteractive operations for Google Colab."""
import hashlib
import json
import math
import os
from pathlib import Path
import re
import shlex
import shutil
import subprocess
import time
from dataclasses import dataclass


class ColabError(RuntimeError):
    pass


class ColabAuthError(ColabError):
    pass


class ColabAllocationRefused(ColabError):
    pass


class ColabGpuMismatchError(ColabError):
    pass


class ColabAmbiguousCreateError(ColabError):
    pass


class ColabStopUnconfirmedError(ColabError):
    pass


@dataclass(frozen=True)
class ColabAssignment:
    endpoint: str
    accelerator: str
    variant: str
    shape: str


@dataclass(frozen=True)
class ColabConsumption:
    balance_cu: float
    rate_cu_per_hour: float
    assignments_count: int

    def __post_init__(self):
        if any(not math.isfinite(value) or value < 0
               for value in (self.balance_cu, self.rate_cu_per_hour, self.assignments_count)):
            raise ValueError("invalid Colab consumption")


@dataclass(frozen=True)
class ColabStateSnapshot:
    account_email: str
    consumption: ColabConsumption
    assignments: tuple


def parse_cli_version(output):
    if re.findall(r"^Version: (\S+)$", output, re.MULTILINE) != ["0.7.5"]:
        raise ColabError("Colab CLI version 0.7.5 is required")
    return "0.7.5"


def check_cli_version():
    try:
        result = subprocess.run(["colab", "version"], stdin=subprocess.DEVNULL,
                                timeout=30, capture_output=True, text=True, check=True)
    except (OSError, subprocess.SubprocessError) as error:
        raise ColabError(f"Colab version check failed: {error}") from error
    return parse_cli_version(result.stdout)


def validate_gpu_inventory(gpu, output):
    names = {
        "L4": {"NVIDIA L4"},
        "A100": {"NVIDIA A100-SXM4-40GB", "NVIDIA A100-SXM4-80GB"},
        "G4": {"NVIDIA RTX PRO 6000 Blackwell Server Edition"},
    }
    match = re.fullmatch(r"([^,\n]+),\s*([1-9][0-9]* MiB)", output.strip())
    if not match or match[1] not in names.get(gpu, ()):
        raise ColabGpuMismatchError(f"expected one {gpu} GPU, received {output!r}")
    return match.groups()


def classify_new_failure(returncode, stdout, stderr):
    output = (stdout + "\n" + stderr).lower()
    if any(marker in output for marker in ("authorization code", "unauthorized", "eoferror")):
        return "auth"
    if returncode and any(marker in output for marker in (
        "allocation refused", "backend rejected accelerator", "service unavailable",
    )):
        return "refused"
    return "ambiguous"


def build_ssh_proxy_command(config_path):
    return shlex.join(["colab", "--config", str(config_path), "ssh", "--proxy-mode"])


def control_socket_path(session_name):
    if not isinstance(session_name, str) or not session_name:
        raise ValueError("Colab session name is required for SSH control socket")
    digest = hashlib.sha256(session_name.encode("utf-8")).hexdigest()[:24]
    return Path(f"/tmp/colab-cm-{digest}")


def build_ssh_options(config_path, control_path):
    return ["ssh", "-o", f"ProxyCommand={build_ssh_proxy_command(config_path)}",
            "-o", "ControlMaster=auto", "-o", f"ControlPath={control_path}",
            "-o", "ControlPersist=900", "-o", "StrictHostKeyChecking=no",
            "-o", "UserKnownHostsFile=/dev/null", "-o", "LogLevel=ERROR",
            "-o", "BatchMode=yes", "-o", "ConnectTimeout=30"]


def colab_session_name(run_name, branch_id, session_index):
    return f"minase-loop-{run_name}-{branch_id}-s{session_index}"


def is_run_colab_session_name(name, run_name):
    return isinstance(name, str) and re.fullmatch(
        rf"minase-loop-{re.escape(run_name)}-(?:control-[1-9][0-9]*|b[0-9]+)-s[1-9][0-9]*", name
    ) is not None


def read_endpoint_from_config(config_path, session_name):
    if not config_path.exists():
        return None
    try:
        records = json.loads(config_path.read_text(encoding="utf-8"))
    except (OSError, ValueError) as error:
        raise ColabError(f"invalid Colab session config: {error}") from error
    if not isinstance(records, dict):
        raise ColabError("Colab session config must be a JSON object")
    if session_name not in records:
        return None
    entry = records[session_name]
    if not isinstance(entry, dict):
        raise ColabError(f"invalid Colab session entry for {session_name}")
    endpoint = entry.get("endpoint")
    if not isinstance(endpoint, str) or not endpoint.strip():
        raise ColabError(f"missing Colab endpoint for {session_name}")
    return endpoint


def resolve_colab_python():
    executable = shutil.which("colab")
    if executable is None:
        raise ColabAuthError("Colab CLI is unavailable")
    with Path(executable).open(encoding="utf-8") as stream:
        shebang = stream.readline().strip()
    if not shebang.startswith("#!"):
        raise ColabAuthError("Colab CLI has no interpreter shebang")
    interpreter = Path(shebang[2:])
    if not interpreter.is_absolute() or not interpreter.is_file():
        raise ColabAuthError(f"invalid Colab CLI interpreter: {interpreter}")
    return interpreter


def query_status_command():
    return [str(resolve_colab_python()), str(Path(__file__).with_name("colab_query.py")), "status"]


def parse_balance_from_status(output):
    return ColabConsumption(**json.loads(output)["consumption"]).balance_cu


def _run_query(*args):
    try:
        result = subprocess.run([*query_status_command()[:-1], *args], stdin=subprocess.DEVNULL,
                                timeout=60, capture_output=True, text=True, check=True)
        return json.loads(result.stdout)
    except (OSError, subprocess.SubprocessError, ValueError) as error:
        raise ColabAuthError(f"Colab query failed: {error}") from error


def query_state():
    try:
        data = _run_query("status")
        email = data["account_email"]
        if not isinstance(email, str) or not email:
            raise ValueError("missing account email")
        return ColabStateSnapshot(email, ColabConsumption(**data["consumption"]),
                                  tuple(ColabAssignment(**item) for item in data["assignments"]))
    except (TypeError, KeyError, ValueError) as error:
        raise ColabAuthError(f"invalid Colab status: {error}") from error


def _summarize_failure(returncode, stdout, stderr):
    lines = [line.strip() for line in (stderr + "\n" + stdout).splitlines() if line.strip()]
    tail = " | ".join(lines[-3:]) if lines else ""
    return f"rc={returncode}: {tail}" if tail else f"rc={returncode}"


def create_session(*, config_path, session_name, gpu, expected_account_email=None, timeout=180):
    env = {
        **os.environ,
        "COLAB_CLI_ASSIGN_RETRIES": "0",
        "COLAB_CLI_REQUEST_TIMEOUT": "60",
    }
    detail = ""
    try:
        result = subprocess.run(
            ["colab", "--config", str(config_path), "new", "-s", session_name, "--gpu", gpu],
            env=env, stdin=subprocess.DEVNULL, timeout=timeout, capture_output=True, text=True,
        )
        if result.returncode == 0:
            endpoint = read_endpoint_from_config(config_path, session_name)
            if endpoint:
                return endpoint
        kind = classify_new_failure(result.returncode, result.stdout, result.stderr)
        detail = _summarize_failure(result.returncode, result.stdout, result.stderr)
    except (OSError, subprocess.SubprocessError, ValueError, ColabError) as error:
        kind = "ambiguous"
        detail = str(error)
    try:
        state = query_state()
    except ColabError as error:
        raise ColabAmbiguousCreateError(
            f"cannot verify Colab allocation after create ({detail})"
        ) from error
    if (not state.assignments and state.consumption.assignments_count == 0
            and (expected_account_email is None or state.account_email == expected_account_email)):
        if kind == "refused":
            raise ColabAllocationRefused(f"Colab refused the allocation ({detail})")
        if kind == "auth":
            raise ColabAuthError(f"Colab authentication failed ({detail})")
    raise ColabAmbiguousCreateError(f"Colab allocation could not be verified ({detail})")


def unassign_and_verify(*, endpoint, expected_account_email):
    try:
        _run_query("unassign", endpoint, expected_account_email)
        last_error = None
        for attempt in range(4):
            state = query_state()
            if state.account_email != expected_account_email:
                raise ColabError("Colab account changed")
            if (not any(item.endpoint == endpoint for item in state.assignments)
                    and len(state.assignments) == state.consumption.assignments_count):
                return state
            last_error = (
                f"Colab endpoint still assigned: {endpoint}"
                if any(item.endpoint == endpoint for item in state.assignments)
                else f"Colab assignments_count mismatch: {len(state.assignments)} != {state.consumption.assignments_count}"
            )
            if attempt < 3:
                time.sleep(2)
        raise ColabError(last_error)
    except ColabError as error:
        raise ColabStopUnconfirmedError(str(error)) from error
