"""Colab機またはvast.aiの機械で自己対局、学習、出力の照合を順に行い、確定したファイルをNASへ受け取る。

run-cyclesは--machine colab|vastで機械の種類を指定する。
colabでは--sessionと--cycle-cuを必須とし、--vast-instanceは指定できない。
vastでは正の整数の--vast-instanceを必須とし、--sessionと--cycle-cuは指定できない。
cycle1-reference-summaryは開始サイクルが1のときに必須で、それ以外では指定できない。
ほかの引数はすべて明示し、deadlineは時差を含むISO 8601の時刻とする。
generation-commitとtrainer-commitはそれぞれ40桁の16進数字で指定する。
作業場所、ソース、キャッシュは、Colab機では/contentの下のaz、src、cache、vast.aiでは/workspaceの下のaz、src、cacheとする。
ソースの場所にはtrainer-commitの書庫を展開し、導入とビルドを済ませておく。
--nn-cp-per-logitには出力の照合に使う正の有限の勝率尺度を指定し、サイクルとセッションの記録に残す。
--minaseは作業機で集計に使う実行ファイルを指定する。
NASのrootと借りた機械の作業場所は同じ相対パスを使い、接続と転送は1本ずつ実行する。
Colab機にはcolab sshを中継にして接続する。
vast.aiでは起動時にscripts/vast/common/common.pyのssh_addressで接続先を1回だけ照会し、専用の鍵~/.ssh/id_vastaiで直接接続する。

最初のサイクルの前にGPUとCPUを1回照会し、全GPUの機種名とメモリ容量が同じであることを確かめる。
GPUの枚数をN、cpusetのCPU数とcgroupのCPU割当てを周期で割って切り捨てた値の小さいほうをCとする。
cgroupに上限がなければCはcpusetのCPU数とし、v2とv1のどちらの割当ても読めなければエラーにする。
生成器には--threads-per-gpuにNを掛けた--threadsと、--devices Nを渡し、スレッドの総数がCを超えれば起動しない。
学習器はtorchrun --standalone --nproc-per-node Nで起動し、--replay-threadsにfloor(C/N)を渡す。
CがNより小さければ学習を起動しない。
新しいサイクルの自己対局を生成する前に、batch_sizeをmicro_batch_sizeで割った値がgpu_countの倍数であることを確かめる。
新しい学習には--batch-size、--micro-batch-size、--lr-schedule、--sample-multiplier、--weight-decay-targetsを渡す。
再開では--resume、--device cuda、--replay-threads、--lrを渡し、学習器は上の5つの設定をチェックポイントから読んで、--lrを保存値と照合する。
Runner.trainingはsummary.jsonのlrと、config内のbatch_size、micro_batch_size、lr_schedule、sample_multiplier、weight_decay_targetsをOptionsの値と照合する。
出力の照合はGPU 0で行う。
サイクルのmachineにはkind、gpu、gpu_memory_mib、gpu_count、cpu、nproc、cpus_availableを記録し、vastではvast_instanceも残す。
生成の記録にはthreadsの総数、threads_per_gpu、devicesを残す。

--cycles-dirと--base-cycles-dirはrootからの相対ディレクトリを必須とする。
cycles-dirはシード台帳の名前にも使うため、空白文字を含められない。
--branch-from以下のサイクルはbase-cycles-dirから、それより後はcycles-dirから読む。
first-cycleはbranch-fromより後とし、生成、学習、照合の出力はcycles-dirに置く。
本線は--cycles-dir cycles --base-cycles-dir cycles --branch-from 0で実行する。
cycles-dirがcycles以外なら、記録は<cycles-dir>.jsonlと<cycles-dir>-sessions.jsonl、確定したネットはnets/<cycles-dir>/cycle-NNNN.onnxに置く。
生成のシードは、本線と別系列のどちらもサイクル番号×10⁹＋--generation-seed-offsetとする。
加算値は0以上10⁹未満の整数とし、加算値＋対局数の上限は10⁹以下とする。
--start-positionはinitialかshuffled-setupを必須とする。
共有のシード台帳には、本線ではcycle-NNNN-gen、別系列では<cycles-dir>-NNNN-genの名前で登録する。
区間の根拠はdocs/adr/take-the-zero-series-seed-offset-as-a-required-runner-argument-within-one-cycle-interval.mdにある。

投了の閾値は、サイクル1から直前のサイクルまでのsummary.jsonのresign_calibration_gamesから毎回計算する。
集計をサイクルの順、対局を配列の順にAobaZeroの式で適用し、--resign-thresholdで生成器へ渡す。
最初のサイクルの閾値は0であり、各サイクルの記録には閾値、64個の推定、取り込んだ対局数を残す。
較正の状態を別ファイルには保存しない。
方式の理由はdocs/adr/calibrate-the-zero-self-play-resignation-threshold-as-aobazero-does-and-record-the-gumbel-choice-value.mdにある。

生成は--target-positionsを生成器へ渡し、前のサイクルの1局あたりの訓練局面数から見積もった対局数を上限とする。
塊の配置は対局数の上限と塊の対局数で固定し、塊0から連続する確定済み塊のpositionsが初めて目標以上になる塊までをサイクルに含める。
全塊でも目標に届かない場合は全塊を含める。
目標は各対局の生成条件を変えないためconfig.jsonには保存せず、summary.jsonとサイクルのgenerationに記録する。
summary.jsonのchunksは含めた塊の数であり、その範囲のchunk-NNNNN.mnsdとchunk-NNNNN.jsonを検査する。
範囲より後の確定済み塊も転送するが、学習にはsummary.jsonのtraining_filesだけを使う。

リプレイバッファは最新のサイクルからさかのぼり、検証用の対局を含むgamesの合計が--replay-buffer-gamesを超えないサイクルとする。
上限は必須の正の整数とし、次のサイクルを加えると超える時点、またはサイクル1で止める。
最新のサイクルだけで上限を超えればエラーにする。
ファイルは古いサイクルから、各生成のtraining_filesの順に並べる。
新しい学習では一覧を<cycle_path>/train-data.jsonのUTF-8のJSON配列に保存し、教師ファイルと一緒に送り、--data-listで学習器へ渡す。
既存の一覧はバイト列が同じ場合だけ使う。
最新のサイクルだけは--latest-dataの引数で渡し、再開ではチェックポイントの一覧を使う。
リプレイバッファのサイクル番号、replay-buffer-games、生成と学習のコミットをサイクルの記録に残す。
方式の理由はdocs/adr/sample-as-many-positions-as-generated-from-a-zero-replay-buffer-of-the-latest-1-5-million-games.mdにある。

基準の学習率はサイクルの中では一定で、実行器の起動の引数--lrで与える。
停滞の判定の後に利用者が次のサイクルからの値を決めて起動し直し、サイクルの記録には渡した基準の学習率を残す。
方式の理由はdocs/adr/keep-the-zero-learning-rate-constant-after-a-250-update-warmup-and-cut-it-tenfold-on-stalls.mdにある。

NASにsummary.jsonがある生成はconfig.jsonのgeneration_commitを受け入れる。
未完了の生成はgeneration-commitが一致する場合だけ再開する。

自己対局は前のサイクルのtrain/model.onnxを使う。
最初のサイクルではcycle-0000/model.onnxを参照し、ネットがなければエラーにする。
学習後のネットはCPUとTensorRTのバッチ1、7、256の6通りで照合し、本線ではnets/cycle-NNNN.onnxへ読み取り専用で確定する。
記録には各照合の結果を残す。

送信では借りた機械にないファイルを毎回一括で調べ、なければ1回のrsync --files-fromで送る。
同じ接続で照合済みのファイルが借りた機械にあれば、照合を省く。
接続し直すと照合の記録を捨てる。
この方式は、両方の機械で照合済みのファイルが書き換わらないことを前提とする。
未照合のファイル、送り直したファイル、およびcheckpoint.ptは送信後に一括で照合する。
存在確認と検査和の照会のファイル名は標準入力で渡し、コマンドの引数には並べない。
生成の塊の復元も同じ経路を使う。
一括送信と送信後の照合の制限時間は、送信バイト数の合計を1 MB/秒（1 MB = 10⁶ B）で割った秒数に120秒を足す。
受信の制限時間も、実際に転送するバイト数の合計から同じ規則で求める。
vast.aiの接続先の照会は600秒、ほかの外部コマンドは120秒とする。

書き換わらないファイルの検査和と大きさを一括で照会し、手元にあるファイルの検査和が異なればエラーにする。
残りは1回のrsync --files-fromで一時ディレクトリに受け取り、全件のSHA-256が一致してから順に改名して確定する。
各塊ではMNSDをJSONより先に確定する。
生成は残りの塊とログの後にsummary.jsonを確定し、学習はチェックポイント、ネット、ログ、および集計の照合の後にsummary.jsonを確定する。
照合では出力とログの後にcheck.exitを確定する。
生成または学習が0以外で終わった場合は、再開用の塊またはチェックポイントとログを受け取ってから止め、summary.jsonは確定しない。
新しい生成器または学習器を起動するとき、手元に前回のログがあれば別のディレクトリに保存する。
照合が0以外で終わった場合も、出力とログを受け取ってcheck.exitを確定してから止める。
置き換えを許すのは学習中のcheckpoint.ptと追記する台帳だけである。
NASで受信済みの工程は機械を替えても再実行しない。
シードの台帳は既存のものを使い、見つからなければエラーにする。
checkpoint.ptは借りた機械で一時の名前へ複写し、その版の検査和を求めて受け取る。
複写は受信の成否にかかわらず削除する。
工程のstarted.jsonとfinished.jsonは作業機での初回の監視開始と受信完了を保存するので、再開を挟んだ経過秒数には停止中の時間も含む。
借りた機械の照合自体の秒数は別に記録する。

借りた機械では、本体の開始時刻と終了時刻を<stem>.clock-startと<stem>.clock-endに小数点以下9桁のUNIX秒で書く。
作業機では<cycles_dir>-trace.jsonlに、遠隔コマンドの試行ごとのcall行、処理区間のspan行、時計の照会のclock行を追記する。
span行のkindはreceive、send、status、start、query、localのいずれかとする。
書き換わらないファイルのreceive行のlabelは、受信を求めたファイル数の10進表記とする。
status行のresultには照会が返した状態または終了コードを記録し、照会が失敗した場合はnullとする。
各行の開始時刻と終了時刻は、作業機の時計によるUNIX秒で記録する。
各行にサイクル番号を記録し、サイクル開始前はnullとする。
時計の照会は、各プロセスの監視ループに入る直前に1回行う。

監視では借りた機械で1秒ごとに状態を調べ、プロセスの終了、塊のJSON一覧の変化、または待ち時間の上限まで待つ。
必須の--poll-secondsには、借りた機械で1回に待つ最長の秒数を指定する。
生成の監視では返された一覧から新しい塊を受け取り、学習の監視では待ち合わせが戻るたびにチェックポイントを受け取る。
待ち合わせのSSHの制限時間は--poll-secondsに120秒を足した秒数とする。
PIDが残っていて終了コードがなく、プロセスもいなければ異常終了として止める。
接続の終了コード255とHTTP 429だけは30秒間隔で最大5回再試行する。
次のサイクルは、現在の時刻にcycle-minutesを足した時刻がdeadline以前の場合に始める。
Colab機ではCU残高がcycle-cu以上であることも条件とし、vast.aiでは残高を照会しない。
開始条件を満たさなければ正常終了し、機械を止める操作は行わない。
セッションの区間にはmachine_kindを記録する。
colabの区間はsessionと残高の欄を持ち、vastの区間はvast_instanceを持ち、sessionと残高の欄を持たない。
受信、監視、および送信の方式の理由はdocs/adr/receive-zero-outputs-in-batches-and-wait-for-process-ends-on-the-rented-machine.mdにある。
"""

import argparse
from collections.abc import Iterator
from contextlib import contextmanager
from dataclasses import dataclass
from datetime import UTC, datetime, timedelta
import errno
from fnmatch import fnmatchcase
from functools import cached_property
import hashlib
import importlib.util
import inspect
from itertools import batched
import json
import math
import os
from pathlib import Path
import re
import shlex
import shutil
import subprocess
import sys
import tempfile
import time
from typing import BinaryIO

from . import rl

MIN_TRANSFER_BYTES_PER_SECOND = 250_000


class RemotePaths:
    """機械の種類から作業場所と実行ファイルの配置を導く。"""

    def __init__(self, kind: str):
        base = {"colab": "/content", "vast": "/workspace"}[kind]
        source = base + "/src"
        self.work = base + "/az"
        self.source = source + "/tools/train/zero"
        self.cache = base + "/cache"
        self.fixture = source + "/crates/minase/tests/fixtures/nn-positions.jsonl"
        self.engine = source + "/target/release/minase"
        self.uv = ["uv", "run", "--frozen", "--project", self.source]
        self.python = [*self.uv, "python"]
        self.trainer = [*self.python, "-m", "minase_zero"]


@dataclass(frozen=True)
class Options:
    root: Path
    cycles_dir: Path
    base_cycles_dir: Path
    branch_from: int
    machine: str
    vast_instance: int | None
    session: str | None
    colab_config: Path | None
    generation_commit: str
    trainer_commit: str
    first_cycle: int
    last_cycle: int
    deadline: datetime
    cycle_minutes: float
    cycle_cu: float | None
    target_positions: int
    start_position: str
    generation_seed_offset: int
    chunks: int
    simulations: int
    threads_per_gpu: int
    games_per_thread: int
    replay_buffer_games: int
    batch_size: int
    micro_batch_size: int
    lr: float
    lr_schedule: str
    sample_multiplier: int
    momentum: float
    weight_decay: float
    weight_decay_targets: str
    clip_grad_norm: float
    value_lambda: float
    precision: str
    checkpoint_steps: int
    train_seed_base: int
    minase: Path
    nn_cp_per_logit: float
    poll_seconds: float
    cycle1_reference_summary: Path | None

    def __post_init__(self) -> None:
        for name in ("cycles_dir", "base_cycles_dir"):
            path = getattr(self, name)
            if path.is_absolute() or not path.parts or ".." in path.parts:
                raise ValueError(f"{name} must be a relative directory without '..'")
        if any(character.isspace() for character in str(self.cycles_dir)):
            raise ValueError("cycles_dir must contain no whitespace because it names seed-ledger entries")
        if type(self.branch_from) is not int or not 0 <= self.branch_from < self.first_cycle:
            raise ValueError("branch-from must be nonnegative and less than first-cycle")
        if self.machine == "colab":
            if self.colab_config is None:
                raise ValueError("--colab-config is required for colab")
            if self.vast_instance is not None:
                raise ValueError("--vast-instance cannot be used with --machine colab")
            if self.session is None or re.fullmatch(r"[A-Za-z0-9_-]+", self.session) is None:
                raise ValueError("--session is required for colab and must contain only letters, digits, underscores or hyphens")
            if self.cycle_cu is None or not math.isfinite(self.cycle_cu) or self.cycle_cu <= 0:
                raise ValueError("--cycle-cu is required for colab and must be finite and positive")
        elif self.machine == "vast":
            if self.colab_config is not None:
                raise ValueError("--colab-config cannot be used with --machine vast")
            if type(self.vast_instance) is not int or self.vast_instance < 1:
                raise ValueError("--vast-instance is required for vast and must be a positive integer")
            if self.session is not None or self.cycle_cu is not None:
                raise ValueError("--session and --cycle-cu cannot be used with --machine vast")
        else:
            raise ValueError("--machine must be colab or vast")
        for name in ("generation_commit", "trainer_commit"):
            if re.fullmatch(r"[0-9a-fA-F]{40}", getattr(self, name)) is None:
                raise ValueError(f"{name} must be 40 hexadecimal digits")
        for name in ("first_cycle", "last_cycle", "target_positions", "chunks", "simulations",
                     "threads_per_gpu", "games_per_thread", "replay_buffer_games",
                     "batch_size", "micro_batch_size", "sample_multiplier", "checkpoint_steps"):
            if type(getattr(self, name)) is not int or getattr(self, name) < 1:
                raise ValueError(f"{name} must be a positive integer")
        if self.batch_size % self.micro_batch_size:
            raise ValueError("batch_size must be a multiple of micro_batch_size")
        if self.lr_schedule not in ("constant", "cosine"):
            raise ValueError("lr_schedule must be constant or cosine")
        if self.weight_decay_targets not in ("all", "weights"):
            raise ValueError("weight_decay_targets must be all or weights")
        if self.start_position not in ("shuffled-setup", "initial"):
            raise ValueError("start_position must be shuffled-setup or initial")
        if type(self.generation_seed_offset) is not int or not 0 <= self.generation_seed_offset < 10**9:
            raise ValueError("generation_seed_offset must be an integer in [0, 1000000000)")
        if self.last_cycle < self.first_cycle:
            raise ValueError("last_cycle must be at least first_cycle")
        if (self.first_cycle == 1) != (self.cycle1_reference_summary is not None):
            raise ValueError("cycle1-reference-summary is required exactly when first-cycle is 1")
        if self.deadline.utcoffset() is None:
            raise ValueError("deadline must include a UTC offset")
        for name in ("nn_cp_per_logit", "cycle_minutes", "lr", "momentum", "clip_grad_norm", "poll_seconds"):
            value = getattr(self, name)
            if not math.isfinite(value) or value <= 0:
                raise ValueError(f"{name} must be finite and positive")
        if not math.isfinite(self.weight_decay) or self.weight_decay < 0:
            raise ValueError("weight_decay must be finite and nonnegative")
        if not math.isfinite(self.value_lambda) or not 0 <= self.value_lambda <= 1:
            raise ValueError("value_lambda must be in [0, 1]")
        if self.precision not in ("bf16", "fp32"):
            raise ValueError("precision must be bf16 or fp32")
        if (type(self.train_seed_base) is not int or self.train_seed_base < 0
                or self.train_seed_base + self.last_cycle >= 2**64):
            raise ValueError("training seeds must fit uint64")

    def cycle_path(self, cycle: int) -> str:
        """分岐番号だけで参照先を決め、ファイルの有無では切り替えない。"""
        directory = self.base_cycles_dir if cycle <= self.branch_from else self.cycles_dir
        return (directory / f"cycle-{cycle:04d}").as_posix()

    def network_path(self, cycle: int) -> str:
        """系列に対応する確定ネットの相対パスを返す。"""
        directory = Path("nets") if self.cycles_dir == Path("cycles") else Path("nets") / self.cycles_dir
        return (directory / f"cycle-{cycle:04d}.onnx").as_posix()


def add_arguments(parser: argparse.ArgumentParser) -> None:
    """run-cyclesの引数を登録し、機械ごとの組合せはOptionsで検査する。"""
    for name in ("root", "minase", "cycles-dir", "base-cycles-dir"):
        parser.add_argument(f"--{name}", type=Path, required=True)
    parser.add_argument("--machine", choices=("colab", "vast"), required=True)
    parser.add_argument("--vast-instance", type=int)
    parser.add_argument("--session")
    parser.add_argument("--colab-config", type=Path)
    parser.add_argument("--cycle-cu", type=float)
    for name in ("generation-commit", "trainer-commit"):
        parser.add_argument(f"--{name}", required=True)
    parser.add_argument("--deadline", type=datetime.fromisoformat, required=True)
    for name in ("first-cycle", "last-cycle", "target-positions", "chunks", "simulations", "threads-per-gpu",
                 "games-per-thread", "replay-buffer-games", "batch-size", "checkpoint-steps",
                 "train-seed-base", "branch-from", "generation-seed-offset", "micro-batch-size", "sample-multiplier"):
        parser.add_argument(f"--{name}", type=int, required=True)
    for name in ("nn-cp-per-logit", "cycle-minutes", "lr", "momentum", "weight-decay", "clip-grad-norm",
                 "value-lambda", "poll-seconds"):
        parser.add_argument(f"--{name}", type=float, required=True)
    parser.add_argument("--start-position", choices=("shuffled-setup", "initial"), required=True)
    parser.add_argument("--lr-schedule", choices=("constant", "cosine"), required=True)
    parser.add_argument("--weight-decay-targets", choices=("all", "weights"), required=True)
    parser.add_argument("--precision", choices=("bf16", "fp32"), required=True)
    parser.add_argument("--cycle1-reference-summary", type=Path)


def read_json(path: Path) -> dict:
    value = json.loads(path.read_text(encoding="utf-8"))
    if not isinstance(value, dict):
        raise ValueError(f"{path}: expected a JSON object")
    return value


class GenerationLaunchSettingsError(ValueError):
    """生成器を最初に起動した構成を復元できない。"""


def _generation_launch_settings(path: Path) -> dict[str, int]:
    try:
        config = read_json(path)
        threads, per_gpu, devices = (config[key] for key in ("threads", "threads_per_gpu", "devices"))
    except (OSError, ValueError, KeyError) as error:
        raise GenerationLaunchSettingsError(f"cannot read generation launch settings: {path}") from error
    if (any(type(value) is not int or value <= 0 for value in (threads, per_gpu, devices))
            or threads != per_gpu * devices):
        raise GenerationLaunchSettingsError(f"invalid generation launch settings: {path}")
    return {"threads": threads, "threads_per_gpu": per_gpu, "devices": devices}


def summaries(options: Options, cycle: int) -> Path:
    return options.root / options.cycle_path(cycle) / "selfplay/summary.json"


def game_counts(path: Path, target_positions: int, chunks: int) -> tuple[int, int]:
    """検証用の対局も含む局数から、必要な対局数と塊の対局数を切り上げる。"""
    summary = read_json(path)
    for field in ("games", "training_positions"):
        if type(summary[field]) is not int or summary[field] <= 0:
            raise ValueError(f"{path}: {field} must be a positive integer")
    games, positions = summary["games"], summary["training_positions"]
    if min(target_positions, chunks) <= 0:
        raise ValueError("target positions and chunks must be positive")
    count = (target_positions * games + positions - 1) // positions
    return count, (count + chunks - 1) // chunks


def resignation(options: Options, cycle: int) -> dict:
    """分岐元も含めた過去の全サイクルから、そのサイクルの投了を較正する。"""
    return rl.resign_calibration([summaries(options, previous) for previous in range(1, cycle)])


def replay_buffer(options: Options, cycle: int, replay_buffer_games: int) -> tuple[list[int], list[str], list[str]]:
    """局数の上限内のサイクル番号、古い順のファイル、最新のファイルを返す。"""
    by_cycle = []
    games = 0
    for previous in range(cycle, 0, -1):
        path = summaries(options, previous)
        summary = read_json(path)
        count = summary["games"]
        if type(count) is not int or count <= 0:
            raise ValueError(f"{path}: games must be a positive integer")
        if games + count > replay_buffer_games:
            if previous == cycle:
                raise ValueError(f"{path}: latest cycle exceeds replay-buffer-games")
            break
        games += count
        names = summary["training_files"]
        if not isinstance(names, list) or not names:
            raise ValueError(f"{path}: training_files must be a nonempty list")
        current = []
        for name in names:
            if not isinstance(name, str) or re.fullmatch(r"chunk-[0-9]+\.mnsd", name) is None:
                raise ValueError(f"{path}: invalid training file: {name!r}")
            current.append((path.parent / name).relative_to(options.root).as_posix())
        by_cycle.append(current)
        if games == replay_buffer_games:
            break
    files = [name for current in reversed(by_cycle) for name in current]
    if not files or len(set(files)) != len(files):
        raise ValueError("replay buffer must contain distinct files")
    return list(range(cycle - len(by_cycle) + 1, cycle + 1)), files, by_cycle[0]


def parse_balance(output: str) -> float:
    matches = re.findall(r"^\s*Current balance:\s*([0-9]+(?:\.[0-9]+)?)\s+compute units\s*$",
                         output, re.MULTILINE)
    if len(matches) != 1 or not math.isfinite(float(matches[0])):
        raise ValueError("colab usage: expected one finite Current balance in compute units")
    return float(matches[0])


def can_start(now: datetime, deadline: datetime, minutes: float, balance: float, cu: float) -> bool:
    return now + timedelta(minutes=minutes) <= deadline and balance >= cu


def sha256(path: Path) -> str:
    with path.open("rb") as source:
        return hashlib.file_digest(source, "sha256").hexdigest()


def _sync_replace(temporary: Path, path: Path) -> None:
    with temporary.open("rb") as source:
        os.fsync(source.fileno())
    os.replace(temporary, path)
    directory = os.open(path.parent, os.O_RDONLY | os.O_DIRECTORY)
    try:
        os.fsync(directory)
    finally:
        os.close(directory)


def _write(path: Path, contents: bytes) -> None:
    path.parent.mkdir(parents=True, exist_ok=True)
    descriptor, name = tempfile.mkstemp(prefix=f".{path.name}.", suffix=".tmp", dir=path.parent)
    temporary = Path(name)
    try:
        with os.fdopen(descriptor, "wb") as output:
            output.write(contents)
        _sync_replace(temporary, path)
    finally:
        temporary.unlink(missing_ok=True)


def _json_bytes(value: dict | list[str]) -> bytes:
    return (json.dumps(value, ensure_ascii=False, allow_nan=False) + "\n").encode("utf-8")


def read_rows(path: Path) -> list[dict]:
    if not path.exists():
        return []
    rows = [json.loads(line) for line in path.read_text(encoding="utf-8").splitlines()]
    if any(not isinstance(row, dict) for row in rows):
        raise ValueError(f"{path}: expected JSON objects")
    return rows


def append_cycle(path: Path, row: dict) -> None:
    """同じサイクルの二重登録を拒否し、全体を一時ファイルから置き換える。"""
    rows = read_rows(path)
    if any(previous["cycle"] == row["cycle"] for previous in rows):
        raise ValueError(f"{path}: duplicate cycle {row['cycle']}")
    contents = path.read_bytes() if path.exists() else b""
    if contents and not contents.endswith(b"\n"):
        contents += b"\n"
    _write(path, contents + _json_bytes(row))


def seed_registration(ledger: Path, name: str, seed: int, games: int) -> dict:
    return rl.register_seed_range(ledger, name, seed, games, reuse_existing=True)


def load_vast_common():
    """リポジトリ内のvast.ai操作モジュールを、ファイルの位置から読み込む。"""
    path = Path(__file__).resolve().parents[4] / "scripts/vast/common/common.py"
    spec = importlib.util.spec_from_file_location("minase_zero_vast_common", path)
    if spec is None or spec.loader is None:
        raise RuntimeError(f"cannot load vast.ai helpers: {path}")
    module = importlib.util.module_from_spec(spec)
    spec.loader.exec_module(module)
    return module



def load_colab_ops():
    path = Path(__file__).resolve().parents[4] / "scripts/colab/colab_ops.py"
    spec = importlib.util.spec_from_file_location("minase_zero_colab_ops", path)
    if spec is None or spec.loader is None:
        raise RuntimeError(f"cannot load Colab helpers: {path}")
    module = importlib.util.module_from_spec(spec)
    spec.loader.exec_module(module)
    return module


def machine_info(cgroup: str) -> dict:
    """GPUとCPUの割当てを調べる。

    Remote.machineがこの関数のソースを送るため、依存の読み込みも関数内で完結させる。
    """
    import os
    from pathlib import Path
    import subprocess

    output = subprocess.check_output([
        "nvidia-smi", "--query-gpu=name,memory.total", "--format=csv,noheader,nounits",
    ], text=True)
    gpus = [(name.strip(), int(memory.strip()))
            for name, memory in (line.rsplit(",", 1) for line in output.strip().splitlines())]
    if not gpus or any(not name or memory <= 0 for name, memory in gpus):
        raise ValueError("incomplete GPU information")
    if any(gpu != gpus[0] for gpu in gpus):
        raise ValueError("all GPUs must have the same model and memory capacity")
    models = [line.split(":", 1)[1].strip()
              for line in Path("/proc/cpuinfo").read_text().splitlines() if line.startswith("model name")]
    count = int(subprocess.check_output(["nproc"], text=True))
    cpuset = len(os.sched_getaffinity(0))
    if not models or not models[0] or count < 1 or cpuset < 1:
        raise ValueError("incomplete CPU information")
    root = Path(cgroup)
    v2, v1 = root / "cpu.max", root / "cpu/cpu.cfs_quota_us"
    if v2.is_file():
        quota_text, period_text = v2.read_text().split()
        quota = None if quota_text == "max" else int(quota_text)
        period = int(period_text)
    elif v1.is_file():
        quota_value = int(v1.read_text())
        quota = None if quota_value == -1 else quota_value
        period = int((root / "cpu/cpu.cfs_period_us").read_text())
    else:
        raise ValueError("cannot read cgroup CPU allocation")
    if period <= 0 or (quota is not None and quota <= 0):
        raise ValueError("cgroup CPU quota and period must be positive")
    available = cpuset if quota is None else min(cpuset, quota // period)
    return {"gpu": gpus[0][0], "gpu_memory_mib": gpus[0][1], "gpu_count": len(gpus),
            "cpu": models[0], "nproc": count, "cpus_available": available}


class Trace:
    """作業機で計測した時刻を、確定済みの記録を残して追記する。"""

    def __init__(self, path: Path):
        self.path = path
        self.cycle: int | None = None
        self._file: BinaryIO | None = None

    def write(self, event: str, **fields) -> None:
        if self._file is None:
            self.path.parent.mkdir(parents=True, exist_ok=True)
            self._file = self.path.open("ab")
        self._file.write(_json_bytes({"event": event, "cycle": self.cycle, **fields}))
        self._file.flush()

    def close(self) -> None:
        if self._file is not None:
            self._file.close()
            self._file = None

    @staticmethod
    @contextmanager
    def span(trace: "Trace | None", kind: str, label: str, **fields) -> Iterator[dict]:
        if trace is None:
            yield fields
            return
        started = time.time()
        ok = False
        try:
            yield fields
            ok = True
        finally:
            trace.write("span", kind=kind, label=label, started=started, ended=time.time(), ok=ok, **fields)


class Remote:
    """ssh、rsync、残高の照会を逐次実行し、接続障害だけを有限回再試行する。"""

    def __init__(self, session: str | None, colab_config: Path | None = None):
        self.colab_config = colab_config
        self.session = session
        self.trace: Trace | None = None

    def connect(self, kind: str, vast_instance: int | None) -> None:
        """実行器の起動時に接続先を決め、以後のSSHとrsyncで共有する。"""
        self.kind = kind
        self.vast_instance = vast_instance
        self.paths = RemotePaths(kind)
        self.verified: dict[str, str] = {}
        if kind == "colab":
            if self.colab_config is None:
                raise ValueError("--colab-config is required for colab")
            self.host = "colab"
            ops = load_colab_ops()
            self.ssh = ops.build_ssh_options(
                self.colab_config, ops.control_socket_path(self.session),
            )
        else:
            common = load_vast_common()
            self.host, port = common.ssh_address(vast_instance, 600)
            self.ssh = ["ssh", *common.ssh_options(port, "-p"), "-o", "ControlMaster=auto",
                        "-o", f"ControlPath=/tmp/vast-cm-{vast_instance}", "-o", "ControlPersist=900"]
        host = f"[{self.host}]" if ":" in self.host else self.host
        self.rsync_root = f"root@{host}:{self.paths.work}/"

    def _before_retry(self, argv: list[str]) -> None:
        pass

    def _call(self, argv: list[str], timeout: float, input_text: str | None = None) -> str:
        for attempt in range(6):
            started = time.time()
            try:
                input_options = {"stdin": subprocess.DEVNULL} if input_text is None else {"input": input_text}
                result = subprocess.run(argv, **input_options, capture_output=True, text=True,
                                        encoding="utf-8", timeout=timeout)
            except subprocess.TimeoutExpired as error:
                if self.trace is not None:
                    self.trace.write("call", program=argv[0], started=started, ended=time.time(), returncode=None)
                if argv[0] != "rsync" or attempt == 5:
                    raise RuntimeError(f"{argv[0]} timed out after {timeout} seconds") from error
            else:
                if self.trace is not None:
                    self.trace.write("call", program=argv[0], started=started, ended=time.time(), returncode=result.returncode)
                if result.returncode == 0:
                    return result.stdout
                detail = result.stderr + result.stdout
                transient = (result.returncode == 255
                             or re.search(r"\bHTTP(?:\s+Error|/[0-9.]+)?\s*:?\s*429\b", detail) is not None
                             or (argv[0] == "rsync" and (result.returncode in (12, 30, 35)
                                 or re.search(r"\b(?:code|status) 255\b", detail) is not None)))
                if not transient or attempt == 5:
                    raise RuntimeError(f"{argv[0]} exited {result.returncode}: {detail.strip()}")
            self._before_retry(argv)
            print(f"{datetime.now(UTC).isoformat()} connection retry={attempt + 1}/5", file=sys.stderr)
            time.sleep(30)
        raise AssertionError("retry loop did not return")

    def shell(self, script: str, timeout: float, input_text: str | None = None) -> str:
        command = shlex.join(["bash", "-c", f"set -e\ncd {self.paths.work}\n" + script])
        return self._call([*self.ssh, f"root@{self.host}", command], timeout, input_text)

    def clock(self, stem: str) -> float:
        started = time.time()
        output = self.shell("date +%s.%N", 120)
        ended = time.time()
        value = output.removesuffix("\n")
        if re.fullmatch(r"[0-9]+\.[0-9]{9}", value) is None:
            raise ValueError(f"invalid remote clock for {stem}: {output!r}")
        remote = float(value)
        if self.trace is not None:
            self.trace.write("clock", started=started, remote=remote, ended=ended, stem=stem)
        return remote

    def exists(self, relative: str) -> bool:
        with Trace.span(self.trace, "query", relative):
            return self.shell(f"if test -f {shlex.quote(relative)}; then echo yes; else echo no; fi", 120).strip() == "yes"

    def missing(self, files: list[str]) -> list[str]:
        paths = json.dumps(files)
        with Trace.span(self.trace, "query", str(len(files))):
            script = ("import json,pathlib,sys; print(json.dumps([name for name in json.load(sys.stdin)"
                      " if not pathlib.Path(name).is_file()]))")
            return json.loads(self.shell(shlex.join(["python3", "-c", script]), 120, paths))

    def files(self, relative: str) -> list[str]:
        with Trace.span(self.trace, "query", relative):
            script = ("import json,pathlib; p=pathlib.Path(" + repr(relative) + "); "
                      "print(json.dumps(sorted(x.name for x in p.iterdir() if x.is_file()) if p.exists() else []))")
            return json.loads(self.shell(shlex.join(["python3", "-c", script]), 120))

    def sha256(self, relative: str) -> str:
        digest = self.shell(shlex.join(["sha256sum", "--", relative]), 120).split()[0]
        if re.fullmatch(r"[0-9a-f]{64}", digest) is None:
            raise ValueError(f"invalid remote SHA-256: {relative}")
        return digest

    def size(self, relative: str) -> int:
        output = self.shell(shlex.join(["stat", "-c", "%s", "--", relative]), 120).strip()
        if re.fullmatch(r"[0-9]+", output) is None:
            raise ValueError(f"invalid remote file size for {relative}: {output!r}")
        return int(output)

    def sha256_many(self, files: list[str], timeout: float) -> dict[str, str]:
        output = self.shell("xargs -0 -r sha256sum --zero --", timeout, "".join(name + "\0" for name in files))
        records = output.split("\0")
        if records.pop() != "":
            raise ValueError("incomplete remote SHA-256 output")
        hashes = {}
        for record in records:
            match = re.fullmatch(r"([0-9a-f]{64}) [ *](.+)", record, re.DOTALL)
            if match is None or match[2] in hashes:
                raise ValueError("invalid remote SHA-256 output")
            hashes[match[2]] = match[1]
        if set(hashes) != set(files):
            raise ValueError("remote SHA-256 files differ from requested files")
        return hashes

    def digests(self, files: list[str], timeout: float) -> dict[str, tuple[str, int]]:
        script = """import hashlib, json, os, sys
records = []
for name in json.load(sys.stdin):
    digest = hashlib.sha256()
    with open(name, "rb") as source:
        for block in iter(lambda: source.read(1024 * 1024), b""):
            digest.update(block)
        records.append([name, digest.hexdigest(), os.fstat(source.fileno()).st_size])
print(json.dumps(records))
"""
        records = json.loads(self.shell(shlex.join(["python3", "-c", script]), timeout, json.dumps(files)))
        if not isinstance(records, list):
            raise ValueError("invalid remote file digests")
        digests = {}
        for record in records:
            if not isinstance(record, list) or len(record) != 3:
                raise ValueError("invalid remote file digest record")
            name, digest, size = record
            if (not isinstance(name, str) or name in digests
                    or not isinstance(digest, str) or re.fullmatch(r"[0-9a-f]{64}", digest) is None
                    or type(size) is not int or size < 0):
                raise ValueError(f"invalid remote file digest: {record!r}")
            digests[name] = (digest, size)
        if digests.keys() != set(files):
            raise ValueError("remote file digests differ from requested files")
        return digests

    def upload(self, root: Path, files: list[str], timeout: float) -> None:
        """相対パスの列を1回のrsyncで送り、作業ディレクトリからの配置を保つ。"""
        self._rsync_files(str(root) + "/", self.rsync_root, files, timeout)

    def download_many(self, files: list[str], target: Path, timeout: float) -> None:
        self._rsync_files(self.rsync_root, str(target) + "/", files, timeout)

    def _rsync_files(self, source: str, target: str, files: list[str], timeout: float) -> None:
        with tempfile.NamedTemporaryFile() as manifest:
            manifest.write(("\0".join(files) + "\0").encode("utf-8"))
            manifest.flush()
            self._call(["rsync", "-a", "-s", "--from0", "--files-from", manifest.name,
                        "-e", shlex.join(self.ssh), "--", source, target], timeout)

    def download(self, relative: str, target: Path, timeout: float) -> None:
        self._call(["rsync", "-a", "-s", "-e", shlex.join(self.ssh), "--",
                    self.rsync_root + relative, str(target)], timeout)

    def copy(self, source: str, target: str) -> None:
        """開いたファイルを複写し、改名による置き換えの影響を受けない版を作る。"""
        self.shell(shlex.join(["cp", "--", source, target]), 120)

    def remove(self, relative: str) -> None:
        self.shell(shlex.join(["rm", "-f", "--", relative]), 120)

    def usage(self) -> float:
        ops = load_colab_ops()
        return ops.parse_balance_from_status(self._call(ops.query_status_command(), 120))

    def machine(self) -> dict:
        with Trace.span(self.trace, "query", "machine"):
            script = (inspect.getsource(machine_info)
                      + "\nimport json\nprint(json.dumps(machine_info('/sys/fs/cgroup')))\n")
            info = json.loads(self.shell(shlex.join(["python3", "-c", script]), 120))
            info["kind"] = self.kind
            if self.kind == "vast":
                info["vast_instance"] = self.vast_instance
            return info

    @staticmethod
    def _status_script(stem: str) -> str:
        pid, code = shlex.quote(stem + ".pid"), shlex.quote(stem + ".exit")
        return f"""if test -f {code}; then cat {code}
elif test -f {pid}; then
    pid=$(cat {pid})
    [[ "$pid" =~ ^[1-9][0-9]*$ ]] || exit 1
    if kill -0 "$pid" 2>/dev/null && [[ $(ps -p "$pid" -o stat=) != Z* ]]; then
        echo running
    elif test -f {code}; then cat {code}
    else
        echo {shlex.quote('process disappeared without an exit code: ' + stem)} >&2
        exit 1
    fi
else echo new
fi"""

    @staticmethod
    def _parse_status(stem: str, state: str) -> str | int:
        if state in ("new", "running"):
            return state
        if re.fullmatch(r"[0-9]+", state) is None or int(state) > 255:
            raise ValueError(f"invalid process status for {stem}: {state!r}")
        return int(state)

    def status(self, stem: str) -> str | int:
        with Trace.span(self.trace, "status", stem, result=None) as fields:
            state = self._parse_status(stem, self.shell(self._status_script(stem), 120).strip())
            fields["result"] = state
            return state

    def wait(self, stem: str, watch: str | None, known: frozenset[str], seconds: float) -> tuple[str | int, list[str]]:
        script = """import fnmatch, json, pathlib, subprocess, sys, time
status, watch, seconds = sys.argv[1:]
known = set(json.load(sys.stdin))
directory = pathlib.Path(watch) if watch else None
deadline = time.monotonic() + float(seconds)
while True:
    result = subprocess.run(["bash", "-c", status], stdout=subprocess.PIPE, text=True)
    if result.returncode != 0:
        sys.exit(result.returncode)
    state = result.stdout.strip()
    names = []
    if directory is not None and directory.exists():
        names = [p.name for p in directory.iterdir() if p.is_file()]
    remaining = deadline - time.monotonic()
    if (state != "running" or remaining <= 0
            or (directory is not None and {n for n in names if fnmatch.fnmatchcase(n, "chunk-*.json")} != known)):
        print(json.dumps([state, sorted(names)]))
        break
    time.sleep(min(1, remaining))
"""
        command = shlex.join(["python3", "-c", script, self._status_script(stem), watch if watch is not None else "",
                              str(seconds)])
        with Trace.span(self.trace, "status", stem, result=None) as fields:
            state, names = json.loads(self.shell(command, seconds + 120, json.dumps(sorted(known))))
            parsed = self._parse_status(stem, state)
            fields["result"] = parsed
            return parsed, names

    def start(self, stem: str, body: str, stdout: str, stderr: str) -> None:
        with Trace.span(self.trace, "start", stem):
            # 再試行でもPIDと終了コードを確かめ、受信だけが失敗した起動を繰り返さない。
            code = shlex.quote(stem + ".exit")
            temporary = shlex.quote(stem + ".exit.tmp")
            clock_start = shlex.quote(stem + ".clock-start")
            clock_end = shlex.quote(stem + ".clock-end")
            job = (f"date +%s.%N > {clock_start} || exit\n"
                   "(\nset -euo pipefail\nsource " + self.paths.source + "/env.sh\n"
                   f"export XDG_CACHE_HOME={self.paths.cache} PYTHONPATH={self.paths.source}\n{body}\n)\n"
                   f"result=$?\ndate +%s.%N > {clock_end} || exit\n"
                   f"printf '%s\\n' \"$result\" > {temporary}\nmv -- {temporary} {code}\n")
            redirect = (f"> {shlex.quote(stdout)} 2>&1" if stdout == stderr else
                        f"> {shlex.quote(stdout)} 2> {shlex.quote(stderr)}")
            script = (f"mkdir -p -- {shlex.quote(str(Path(stem).parent))}\n"
                      f"state=$(\n{self._status_script(stem)}\n) || exit 1\n"
                      'if [[ "$state" == new ]]; then\n'
                      f"setsid nohup bash -c {shlex.quote(job)} {redirect} < /dev/null &\n"
                      f"echo $! > {shlex.quote(stem + '.pid')}\nfi")
            self.shell(script, 120)


def _remove_staging_dir(staging: Path, *, attempts: int = 6, delay: float = 0.5) -> None:
    """共有ストレージ上の削除や時間切れ後の後始末で起きる一時的なENOTEMPTY/EBUSYを再試行する。"""
    for attempt in range(attempts):
        try:
            shutil.rmtree(staging)
            return
        except FileNotFoundError:
            if not staging.exists():
                return
            if attempt + 1 == attempts:
                raise
            time.sleep(delay * (2 ** attempt))
        except OSError as error:
            if error.errno not in (errno.ENOTEMPTY, errno.EBUSY) or attempt + 1 == attempts:
                raise
            time.sleep(delay * (2 ** attempt))


def receive_many(remote: Remote, root: Path, files: list[str]) -> int:
    """全件の照合が済んだ後に、書き換わらないファイルを列の順に確定する。"""
    with Trace.span(remote.trace, "receive", str(len(files))):
        if not files:
            return 0
        digests = remote.digests(files, 120)
        pending = []
        total_bytes = 0
        for name in files:
            expected, size = digests[name]
            path = root / name
            if path.exists():
                if sha256(path) != expected:
                    raise ValueError(f"immutable file differs: {name}")
            else:
                pending.append(name)
                total_bytes += size
        if not pending:
            return 0
        staging = Path(tempfile.mkdtemp(dir=root, prefix=".receive-"))
        succeeded = False
        try:
            remote.download_many(pending, staging, 120 + total_bytes / MIN_TRANSFER_BYTES_PER_SECOND)
            for name in pending:
                if sha256(staging / name) != digests[name][0]:
                    raise ValueError(f"checksum mismatch: {name}")
            for name in pending:
                path = root / name
                path.parent.mkdir(parents=True, exist_ok=True)
                _sync_replace(staging / name, path)
            succeeded = True
        finally:
            try:
                _remove_staging_dir(staging)
            except OSError:
                if succeeded:
                    raise
        return len(pending)


def receive(remote: Remote, root: Path, relative: str) -> bool:
    """借りた機械で複写したチェックポイントを照合し、手元の版を置き換える。"""
    with Trace.span(remote.trace, "receive", relative):
        path = root / relative
        source = str(Path(relative).with_name(f".{path.name}.snapshot"))
        try:
            remote.copy(relative, source)
            expected = remote.sha256(source)
            if path.exists() and sha256(path) == expected:
                return False
            timeout = 120 + remote.size(source) / MIN_TRANSFER_BYTES_PER_SECOND
            path.parent.mkdir(parents=True, exist_ok=True)
            staging = Path(tempfile.mkdtemp(dir=path.parent, prefix=f".{path.name}-"))
            temporary = staging / path.name
            succeeded = False
            try:
                remote.download(source, temporary, timeout)
                if sha256(temporary) != expected:
                    raise ValueError(f"checksum mismatch: {relative}")
                _sync_replace(temporary, path)
                succeeded = True
            finally:
                try:
                    _remove_staging_dir(staging)
                except OSError:
                    if succeeded:
                        raise
            return True
        finally:
            remote.remove(source)


def send(remote: Remote, root: Path, files: list[str]) -> None:
    """不足分を一括送信し、借りた機械で照合済みのファイルは書き換わらないものとして扱う。"""
    with Trace.span(remote.trace, "send", str(len(files))):
        missing = remote.missing(files)
        for name in missing:
            remote.verified.pop(name, None)
        expected = {name: sha256(root / name) for name in files if name not in remote.verified}
        if not expected:
            return
        timeout = 120 + sum((root / name).stat().st_size for name in missing) / MIN_TRANSFER_BYTES_PER_SECOND
        if missing:
            remote.upload(root, missing, timeout)
        actual = remote.sha256_many(list(expected), timeout)
        for name, digest in expected.items():
            if actual[name] != digest:
                raise ValueError(f"checksum mismatch: {name}")
        remote.verified.update((name, digest) for name, digest in expected.items() if Path(name).name != "checkpoint.pt")


def chunk_files(names: list[str]) -> list[str]:
    """確定印のある塊を番号順に並べ、各塊ではJSONを最後にする。"""
    files = []
    for name in sorted((n for n in names if re.fullmatch(r"chunk-[0-9]+\.json", n)),
                       key=lambda n: int(n[6:-5])):
        stem = name[:-5]
        chunk = [stem + ".mnsd", name]
        if any(part not in names for part in chunk):
            raise ValueError(f"incomplete committed chunk: {stem}")
        files.extend(chunk)
    return files


def publish_network(options: Options, cycle: int) -> str:
    source = options.root / options.cycle_path(cycle) / "train/model.onnx"
    target = options.root / options.network_path(cycle)
    digest = sha256(source)
    if target.exists():
        if sha256(target) != digest:
            raise ValueError(f"immutable network differs: {target}")
        return digest
    target.parent.mkdir(parents=True, exist_ok=True)
    temporary = target.with_name(f".{target.name}.tmp")
    try:
        shutil.copyfile(source, temporary)
        if sha256(temporary) != digest:
            raise ValueError(f"checksum mismatch: {target}")
        temporary.chmod(0o444)
        _sync_replace(temporary, target)
    finally:
        temporary.unlink(missing_ok=True)
    return digest


class Runner:
    """確定済みのNASのファイルと借りた機械のプロセス状態から、サイクルの続きを決める。"""

    def __init__(self, options: Options, remote: Remote):
        self.options = options
        self.root = options.root
        self.remote = remote
        remote.trace = Trace(self.root / f"{options.cycles_dir}-trace.jsonl")
        remote.connect(options.machine, options.vast_instance)
        self.paths = remote.paths

    @cached_property
    def machine(self) -> dict:
        return self.remote.machine()

    def log(self, cycle: int, message: str) -> None:
        print(f"{datetime.now(UTC).isoformat()} cycle={cycle:04d} {message}", file=sys.stderr, flush=True)

    def _begin(self, stem: str) -> None:
        path = self.root / (stem + ".started.json")
        if not path.exists():
            _write(path, _json_bytes({"started_at": datetime.now(UTC).isoformat()}))

    def _finish(self, stem: str) -> float:
        path = self.root / (stem + ".finished.json")
        if not path.exists():
            started = datetime.fromisoformat(read_json(self.root / (stem + ".started.json"))["started_at"])
            ended = datetime.now(UTC)
            _write(path, _json_bytes({"finished_at": ended.isoformat(),
                                     "elapsed_seconds": (ended - started).total_seconds()}))
        return read_json(path)["elapsed_seconds"]

    def _monitor(self, cycle: int, stem: str, *, watch: str | None = None,
                 checkpoint: str | None = None) -> tuple[int, list[str]]:
        self.remote.clock(stem)
        known: frozenset[str] = frozenset()
        while True:
            state, names = self.remote.wait(stem, watch, known, self.options.poll_seconds)
            if state == "new":
                raise RuntimeError(f"job was not started: {stem}")
            count = 0
            if watch is not None and state == "running":
                files = self._generation_files(watch, names)
                if files:
                    count = receive_many(self.remote, self.root, files)
                known = frozenset(name for name in names if fnmatchcase(name, "chunk-*.json"))
            elif checkpoint is not None and self.remote.exists(checkpoint):
                count = int(receive(self.remote, self.root, checkpoint))
            self.log(cycle, f"{Path(stem).name} status={state} received={count}")
            if isinstance(state, int):
                return state, names

    def _generation_files(self, out: str, names: list[str]) -> list[str]:
        directory = self.root / out
        files = ["config.json"] if "config.json" in names and not (directory / "config.json").exists() else []
        for pair in batched(chunk_files(names), 2, strict=True):
            if any(not (directory / name).is_file() for name in pair):
                files.extend(pair)
        return [f"{out}/{name}" for name in files]

    def _verify_generation_files(self, out: str, names: list[str], *, local_config: bool) -> None:
        directory = self.root / out
        files = ["config.json"] if local_config and "config.json" in names else []
        for pair in batched(chunk_files(names), 2, strict=True):
            if any((directory / name).is_file() for name in pair):
                files.extend(pair)
        if files:
            receive_many(self.remote, self.root, [f"{out}/{name}" for name in files])

    def _archive_logs(self, stem: str, *suffixes: str) -> None:
        """新しい起動のログと区別できるように、前回のログを残す。"""
        paths = (self.root / (stem + suffix) for suffix in suffixes)
        logs = [path for path in paths if path.exists()]
        if logs:
            previous = Path(tempfile.mkdtemp(dir=logs[0].parent, prefix=f"{Path(stem).name}-logs-"))
            for path in logs:
                _sync_replace(path, previous / path.name)

    def restore_generation(self, out: str) -> None:
        directory = self.root / out
        if (directory / "config.json").exists():
            names = ["config.json", *chunk_files([path.name for path in directory.iterdir() if path.is_file()])]
            send(self.remote, self.root, [f"{out}/{name}" for name in names])

    def generation(self, cycle: int, out: str, network: str, seed: int, games: int,
                   chunk_games: int, resign_threshold: float, target_positions: int) -> tuple[dict, float]:
        local_summary = self.root / out / "summary.json"
        config_path = local_summary.parent / "config.json"
        launch_path = config_path.with_name("launch.json")
        if not local_summary.exists():
            had_local_artifacts = config_path.parent.is_dir()
            had_local_config = config_path.is_file()
            state = self.remote.status(out)
            launch = state == "new" and not self.remote.exists(f"{out}/summary.json")
            if not launch and (had_local_artifacts or state == "new"):
                names = self.remote.files(out)
                self._verify_generation_files(out, names, local_config=had_local_config)
            if not had_local_config and self.remote.exists(out + "/config.json"):
                receive_many(self.remote, self.root, [out + "/config.json"])
            if config_path.exists() and read_json(config_path)["generation_commit"] != self.options.generation_commit:
                raise ValueError(f"generation commit differs: {out}")
            if launch:
                first_launch = not launch_path.exists()
                if first_launch and config_path.exists():
                    raise GenerationLaunchSettingsError(f"missing generation launch settings: {launch_path}")
                if not first_launch:
                    _generation_launch_settings(launch_path)
                devices = self.machine["gpu_count"]
                threads = self.options.threads_per_gpu * devices
                if threads > self.machine["cpus_available"]:
                    raise ValueError("generation threads exceed available CPUs")
                send(self.remote, self.root, [network])
                self.restore_generation(out)
                command = [self.paths.engine, "data", "zero-selfplay", "--output-dir", out, "--nn-model", network,
                           "--nn-backend", "tensorrt", "--generation-commit", self.options.generation_commit,
                           "--seed", str(seed), "--games", str(games), "--chunk-games", str(chunk_games),
                           "--target-positions", str(target_positions),
                           "--start-position", self.options.start_position,
                           "--simulations", str(self.options.simulations), "--resign-threshold", repr(float(resign_threshold)),
                           "--threads", str(threads), "--devices", str(devices),
                           "--games-per-thread", str(self.options.games_per_thread)]
                self._archive_logs(out, ".out", ".err")
                self._begin(out)
                self.remote.start(out, shlex.join(command), out + ".out", out + ".err")
                if first_launch:
                    _write(launch_path, _json_bytes({
                        "threads": threads, "threads_per_gpu": self.options.threads_per_gpu, "devices": devices,
                    }))
                state = "running"
            self._begin(out)
            if state == "new":
                code = 0
            else:
                code, names = self._monitor(cycle, out, watch=out)
            if code == 0:
                if not config_path.exists() and "config.json" in names:
                    receive_many(self.remote, self.root, [out + "/config.json"])
                if read_json(config_path)["generation_commit"] != self.options.generation_commit:
                    raise ValueError(f"generation commit differs: {out}")
            files = [*self._generation_files(out, names), out + ".out", out + ".err"]
            if code == 0:
                files.append(out + "/summary.json")
            receive_many(self.remote, self.root, files)
            if code != 0:
                raise RuntimeError(f"generation exited {code}: {out}")
        self._begin(out)
        summary = read_json(local_summary)
        config = read_json(config_path)
        with Trace.span(self.remote.trace, "local", "network-sha256"):
            network_digest = sha256(self.root / network)
        expected = {"network_sha256": network_digest,
                    "nn_backend": "tensorrt", "seed": seed, "games": games, "chunk_games": chunk_games,
                    "simulations": self.options.simulations, "resign_threshold": resign_threshold,
                    "start_position": self.options.start_position}
        if (any(config[key] != value for key, value in expected.items())
                or type(summary["target_positions"]) is not int
                or summary["target_positions"] != target_positions
                or type(summary["games"]) is not int or not 1 <= summary["games"] <= games):
            raise ValueError(f"generation settings differ: {out}")
        chunks = summary["chunks"]
        if type(chunks) is not int or not 1 <= chunks <= (games + chunk_games - 1) // chunk_games:
            raise ValueError(f"invalid generation chunks: {out}")
        if any(not (local_summary.parent / f"chunk-{chunk:05d}{suffix}").is_file()
               for chunk in range(chunks) for suffix in (".mnsd", ".json")):
            raise ValueError(f"missing committed chunks: {out}")
        for relative in (out + ".out", out + ".err"):
            if not (self.root / relative).is_file():
                raise ValueError(f"missing generation log: {relative}")
        return summary, self._finish(out)

    def training_command(self, cycle: int, files: list[str], latest_files: list[str]) -> list[str]:
        devices = self.machine["gpu_count"]
        replay_threads = self.machine["cpus_available"] // devices
        if replay_threads < 1:
            raise ValueError("training requires at least one available CPU per GPU")
        trainer = [*self.paths.uv, "torchrun", "--standalone", "--nproc-per-node", str(devices),
                   "-m", "minase_zero", "train"]
        runtime = ["--device", "cuda", "--replay-threads", str(replay_threads)]
        out = self.options.cycle_path(cycle) + "/train"
        checkpoint = out + "/checkpoint.pt"
        if self.remote.exists(checkpoint):
            return [*trainer, "--resume", out, *runtime, "--lr", str(self.options.lr)]
        if (self.root / checkpoint).exists():
            send(self.remote, self.root, [checkpoint])
            return [*trainer, "--resume", out, *runtime, "--lr", str(self.options.lr)]
        if (self.options.batch_size // self.options.micro_batch_size) % devices:
            raise ValueError("microbatch count K must be a multiple of gpu_count")
        initial = (self.options.cycle_path(0) + "/checkpoint.pt" if cycle == 1 else
                   self.options.cycle_path(cycle - 1) + "/train/checkpoint.pt")
        data_list = self.options.cycle_path(cycle) + "/train-data.json"
        path = self.root / data_list
        contents = _json_bytes(files)
        if path.exists():
            if path.read_bytes() != contents:
                raise ValueError(f"immutable file differs: {data_list}")
        else:
            _write(path, contents)
        command = [*trainer, "--init", initial, "--data-list", data_list,
                   "--latest-data", *latest_files, "--out-dir", out,
                   "--samples", "latest", "--cycle", str(cycle), "--seed", str(self.options.train_seed_base + cycle)]
        for name in ("batch_size", "micro_batch_size", "lr", "lr_schedule", "sample_multiplier",
                     "momentum", "weight_decay", "weight_decay_targets", "clip_grad_norm",
                     "value_lambda", "precision", "checkpoint_steps"):
            command.extend(["--" + name.replace("_", "-"), str(getattr(self.options, name))])
        return [*command, *runtime, "--trainer-commit", self.options.trainer_commit]

    def training(self, cycle: int, files: list[str], latest_files: list[str]) -> tuple[dict, float]:
        out = self.options.cycle_path(cycle) + "/train"
        local_summary = self.root / out / "summary.json"
        if not local_summary.exists():
            state = self.remote.status(out)
            if state == "new" and not self.remote.exists(out + "/summary.json"):
                command = self.training_command(cycle, files, latest_files)
                transfer_files = list(files)
                if "--data-list" in command:
                    transfer_files.append(command[command.index("--data-list") + 1])
                send(self.remote, self.root, transfer_files)
                initial = (self.options.cycle_path(0) + "/checkpoint.pt" if cycle == 1 else
                           self.options.cycle_path(cycle - 1) + "/train/checkpoint.pt")
                send(self.remote, self.root, [initial])
                self._archive_logs(out, ".log")
                self._begin(out)
                self.remote.start(out, shlex.join(command), out + ".log", out + ".log")
                state = "running"
            self._begin(out)
            checkpoint = out + "/checkpoint.pt"
            if state != "new":
                code, _ = self._monitor(cycle, out, checkpoint=checkpoint)
                if code != 0:
                    receive_many(self.remote, self.root, [out + ".log"])
                    raise RuntimeError(f"training exited {code}: {out}")
            # 集計を一時領域で読み、ネットを受信・照合してから完了印を置く。
            with tempfile.TemporaryDirectory(prefix="minase-zero-summary-") as directory:
                staging = Path(directory)
                receive_many(self.remote, staging, [out + "/summary.json"])
                summary = read_json(staging / out / "summary.json")
                receive(self.remote, self.root, checkpoint)
                receive_many(self.remote, self.root, [out + "/model.onnx", out + ".log"])
                with Trace.span(self.remote.trace, "local", "training-network-sha256"):
                    if summary["cycle"] != cycle or summary["network_sha256"] != sha256(self.root / out / "model.onnx"):
                        raise ValueError(f"training summary does not match cycle or network: {out}")
                self._validate_training_summary_settings(summary, out)
                _write(local_summary, (staging / out / "summary.json").read_bytes())
        self._begin(out)
        summary = read_json(local_summary)
        with Trace.span(self.remote.trace, "local", "training-network-sha256"):
            if summary["cycle"] != cycle or summary["network_sha256"] != sha256(self.root / out / "model.onnx"):
                raise ValueError(f"training summary does not match cycle or network: {out}")
        self._validate_training_summary_settings(summary, out)
        return summary, self._finish(out)

    def _validate_training_summary_settings(self, summary: dict, out: str) -> None:
        if summary["lr"] != self.options.lr:
            raise ValueError(
                f"training summary learning rate {summary['lr']} does not match --lr {self.options.lr}: {out}"
            )
        train_config = summary["config"]
        for key in ("batch_size", "micro_batch_size", "lr_schedule", "sample_multiplier", "weight_decay_targets"):
            expected = getattr(self.options, key)
            if train_config[key] != expected:
                flag = "--" + key.replace("_", "-")
                raise ValueError(
                    f"training summary {key} {train_config[key]!r} does not match {flag} {expected!r}: {out}"
                )

    def check_script(self, cycle: int) -> str:
        out = self.options.cycle_path(cycle) + "/check"
        train = self.options.cycle_path(cycle) + "/train"
        elapsed = f'printf "%s\\n" "$((SECONDS - check_started))" > {shlex.quote(out + "/elapsed-seconds")}'
        lines = [f"mkdir -p -- {shlex.quote(out)}", "check_started=$SECONDS",
                 f"trap {shlex.quote(elapsed)} EXIT", "failed=0"]
        network = f"{train}/model.onnx"
        reference = f"{out}/pytorch.json"
        lines.append(shlex.join([*self.paths.trainer, "fixture-eval", "--checkpoint", train + "/checkpoint.pt",
                                 "--onnx", network, "--fixture", self.paths.fixture,
                                 "--out", reference]))
        for batch in (1, 7, 256):
            for backend, label, policy, ptol, vtol in (("cpu", "cpu", "fp16-logits", "1e-4", "1e-4"),
                                                      ("tensorrt", "trt", "probabilities", "5e-2", "5e-2")):
                name = f"{out}/{label}-b{batch}"
                for path in (network, name + ".json", self.paths.cache):
                    if "\n" in path or "\r" in path:
                        raise ValueError(f"USI paths must not contain a newline: {path!r}")
                commands = ["usi", "setoption name RuleSet value lishogi",
                            f"setoption name NnModel value {network}",
                            f"setoption name NnCpPerLogit value {self.options.nn_cp_per_logit}",
                            f"setoption name NnBackend value {backend}",
                            f"setoption name NnBatchSize value {batch}"]
                if backend == "tensorrt":
                    commands.append(f"setoption name NnCacheDir value {self.paths.cache}/nn-eval")
                commands += ["isready", f"nn-eval out {name}.json", "quit"]
                feed = shlex.join(["printf", "%s\\n", *commands])
                engine = shlex.join([self.paths.engine, "--protocol", "usi", "--search", "mcts"])
                stdout = shlex.quote(name + ".usi.log")
                lines.extend([f"if ! {feed} | {engine} > {stdout}; then exit 1; fi",
                              f"if ! grep -Fxq -- 'info string end' {stdout}; then exit 1; fi"])
                compare = [*self.paths.python, self.paths.source + "/nn_compare.py", "--reference", reference,
                           "--candidate", name + ".json", "--policy", policy,
                           "--policy-tolerance", ptol, "--value-tolerance", vtol]
                lines.extend([f"if {shlex.join(compare)} > {shlex.quote(name + '.compare.json')} "
                              f"2> {shlex.quote(name + '.compare.err')}; then",
                              "    code=0", "else", "    code=$?", "    failed=1", "fi",
                              f"printf '%s\\n' \"$code\" > {shlex.quote(name + '.compare.exit')}"])
        lines.append('exit "$failed"')
        return "\n".join(lines)

    def checking(self, cycle: int) -> tuple[dict, float]:
        out = self.options.cycle_path(cycle) + "/check"
        code_path = self.root / (out + ".exit")
        if not code_path.exists():
            state = self.remote.status(out)
            if state == "new":
                send(self.remote, self.root, [f"{self.options.cycle_path(cycle)}/train/{name}"
                                             for name in ("checkpoint.pt", "model.onnx")])
                self._begin(out)
                self.remote.start(out, self.check_script(cycle), out + ".log", out + ".log")
            self._begin(out)
            self._monitor(cycle, out)
            receive_many(self.remote, self.root, [*(f"{out}/{name}" for name in self.remote.files(out)),
                                                  out + ".log", out + ".exit"])
        self._begin(out)
        code = int(code_path.read_text(encoding="utf-8"))
        if code != 0:
            raise RuntimeError(f"network check exited {code}; outputs saved in {self.root / out}")
        results = []
        for batch in (1, 7, 256):
            for backend in ("cpu", "trt"):
                path = self.root / out / f"{backend}-b{batch}.compare"
                status = int(Path(str(path) + ".exit").read_text(encoding="utf-8"))
                output = Path(str(path) + ".json").read_text(encoding="utf-8").strip()
                if status != 0 or len(output.splitlines()) != 1:
                    raise ValueError(f"failed or malformed comparison: {path}")
                results.append({"backend": backend, "batch": batch, "exit_code": status,
                                "stdout": output, "result": json.loads(output)})
        elapsed = float((self.root / out / "elapsed-seconds").read_text(encoding="utf-8"))
        if not math.isfinite(elapsed) or elapsed < 0:
            raise ValueError("invalid remote check elapsed seconds")
        return {"results": results, "elapsed_seconds": elapsed}, self._finish(out)

    def run(self) -> None:
        trace = self.remote.trace
        assert trace is not None
        trace.cycle = None
        try:
            self._run(trace)
        finally:
            trace.close()

    def _run(self, trace: Trace) -> None:
        options = self.options
        try:
            result = subprocess.run([str(options.minase.resolve()), "data", "teacher-stats", "--help"],
                                    capture_output=True, text=True)
        except OSError as error:
            raise RuntimeError(f"cannot run minase data teacher-stats: {options.minase}: {error}") from error
        if result.returncode != 0:
            raise RuntimeError(f"minase data teacher-stats --help exited {result.returncode}: {result.stderr}")
        if not self.remote.exists(self.paths.fixture):
            raise RuntimeError(f"deployed commit {options.trainer_commit} is missing fixture: {self.paths.fixture}")
        mainline = options.cycles_dir == Path("cycles")
        cycles_log = self.root / f"{options.cycles_dir}.jsonl"
        sessions_log = self.root / ("sessions.jsonl" if mainline else f"{options.cycles_dir}-sessions.jsonl")
        seed_name = "cycle" if mainline else options.cycles_dir.as_posix()
        started = datetime.now(UTC)
        cycles = read_rows(cycles_log)
        numbers = [row["cycle"] for row in cycles]
        if len(set(numbers)) != len(numbers):
            raise ValueError(f"{cycles_log}: duplicate cycles")
        start_balance = None
        for cycle in range(options.first_cycle, options.last_cycle + 1):
            trace.cycle = cycle
            if cycle in numbers:
                if not (self.root / options.network_path(cycle)).is_file():
                    raise ValueError(f"recorded cycle has no immutable network: {cycle}")
                self.log(cycle, "already complete")
                continue
            if any(row["cycle"] == cycle for row in read_rows(sessions_log)):
                raise ValueError(f"{sessions_log}: duplicate cycle {cycle}")
            now = datetime.now(UTC)
            if now + timedelta(minutes=options.cycle_minutes) > options.deadline:
                self.log(cycle, "deadline does not allow another cycle")
                return
            if options.machine == "colab":
                balance = self.remote.usage()
                if datetime.now(UTC) + timedelta(minutes=options.cycle_minutes) > options.deadline:
                    self.log(cycle, "deadline does not allow another cycle")
                    return
                if not can_start(datetime.now(UTC), options.deadline, options.cycle_minutes, balance, options.cycle_cu):
                    self.log(cycle, "balance does not allow another cycle")
                    return
                if start_balance is None:
                    start_balance = balance
            machine = self.machine
            cycle_dir = self.root / self.options.cycle_path(cycle)
            if (
                not (cycle_dir / "selfplay/summary.json").exists()
                and (options.batch_size // options.micro_batch_size) % machine["gpu_count"]
            ):
                raise ValueError("microbatch count K must be a multiple of gpu_count")
            calibration = resignation(options, cycle)
            resign_threshold = calibration["threshold"]
            reference = options.cycle1_reference_summary if cycle == 1 else summaries(options, cycle - 1)
            games, chunk_games = game_counts(reference, options.target_positions, options.chunks)
            if options.generation_seed_offset + games > 10**9:
                raise ValueError("generation seed range exceeds the cycle's 1000000000 interval")
            seed = cycle * 10**9 + options.generation_seed_offset
            network = (self.options.cycle_path(0) + "/model.onnx" if cycle == 1 else
                       self.options.cycle_path(cycle - 1) + "/train/model.onnx")
            generation = {"network": network, "network_sha256": sha256(self.root / network), "seed": seed,
                          "games": games, "chunk_games": chunk_games, "resign_threshold": resign_threshold,
                          "target_positions": options.target_positions,
                          "start_position": options.start_position,
                          "games_per_thread": options.games_per_thread,
                          "simulations": options.simulations}
            seed_registration(self.root / "seed-ledger.jsonl", f"{seed_name}-{cycle:04d}-gen", seed, games)
            self.log(cycle, f"generation games={games} chunk_games={chunk_games} resign_threshold={resign_threshold}")
            summary, generation_seconds = self.generation(cycle, self.options.cycle_path(cycle) + "/selfplay", network,
                                                         seed, games, chunk_games, resign_threshold, options.target_positions)
            generation.update(_generation_launch_settings(cycle_dir / "selfplay/launch.json"))
            config = read_json(cycle_dir / "selfplay/config.json")
            generation["generation_commit"] = config["generation_commit"]
            replay_buffer_cycles, files, current_files = replay_buffer(options, cycle, options.replay_buffer_games)
            train_summary, training_seconds = self.training(cycle, files, current_files)
            checks, checking_seconds = self.checking(cycle)
            with Trace.span(trace, "local", "teacher-stats"):
                result = subprocess.run([str(options.minase.resolve()), "data", "teacher-stats", *current_files], cwd=self.root,
                                        capture_output=True, text=True)
                if result.returncode != 0:
                    raise RuntimeError(f"minase data teacher-stats exited {result.returncode}: {result.stderr}")
                stats = json.loads(result.stdout)
                if not isinstance(stats, dict):
                    raise ValueError("minase data teacher-stats must output a JSON object")
            with Trace.span(trace, "local", "publish-network"):
                network_digest = publish_network(options, cycle)
            if options.machine == "colab":
                end_balance = self.remote.usage()
            ended = datetime.now(UTC)
            settings = {"lr": options.lr, "nn_cp_per_logit": options.nn_cp_per_logit,
                        "batch_size": options.batch_size, "micro_batch_size": options.micro_batch_size,
                        "lr_schedule": options.lr_schedule, "sample_multiplier": options.sample_multiplier,
                        "weight_decay_targets": options.weight_decay_targets,
                        "cycles_dir": options.cycles_dir.as_posix(),
                        "base_cycles_dir": options.base_cycles_dir.as_posix(), "branch_from": options.branch_from}
            interval = {**settings, "machine_kind": options.machine, "cycle": cycle,
                        "started_at": started.isoformat(), "ended_at": ended.isoformat()}
            if options.machine == "colab":
                interval.update(session=options.session, start_balance=start_balance,
                                end_balance=end_balance, balance_difference=start_balance - end_balance)
                if end_balance > start_balance:
                    interval["balance_increased"] = True
            else:
                interval["vast_instance"] = options.vast_instance
            record = {**settings, "cycle": cycle, "generation_commit": generation["generation_commit"],
                      "trainer_commit": options.trainer_commit, "generation": generation,
                      "generation_seed_offset": options.generation_seed_offset,
                      "resign_calibration": calibration, "selfplay_summary": summary,
                      "training_files": files, "replay_buffer_cycles": replay_buffer_cycles,
                      "replay_buffer_games": options.replay_buffer_games, "teacher_stats": stats,
                      "training_summary": train_summary, "network_sha256": network_digest, "checks": checks,
                      "elapsed_seconds": {"generation": generation_seconds, "training": training_seconds,
                                          "checking": checking_seconds}, "machine": machine, "interval": interval}
            _json_bytes(record)
            # 各台帳は全体を改名する。2つの台帳の間で中断した場合は二重登録の検査で止める。
            with Trace.span(trace, "local", "append-sessions"):
                append_cycle(sessions_log, interval)
            with Trace.span(trace, "local", "append-cycles"):
                append_cycle(cycles_log, record)
            if options.machine == "colab":
                self.log(cycle, f"complete balance={end_balance}")
                start_balance = end_balance
            else:
                self.log(cycle, "complete")
            started = ended
