"""学習系列のネットワークに対する固定相手との対局評価、対応のあるブートストラップ比較、および推論環境変数の抽出を行う。

主な仕様は次のとおりである（設計判断は
docs/adr/compare-unattended-zero-training-settings-as-sibling-branches-screened-and-ranked-against-pinned-alphabeta.md と
docs/adr/contract-the-interpolation-and-replicate-count-of-the-loop-bootstrap-interval-but-not-its-random-stream.md）。
- 固定相手との対局条件（build_alphabeta_match_command、validate_eval_manifest）: 候補側は固定コミット MCTS_COMMIT
  （8e419486...）の PV-MCTS（800 シミュレーション、NnBatchSize=16）、基準側は評価ネット埋め込みの固定コミット
  ALPHABETA_COMMIT（45d5db54...）の αβ 探索（500 ノード）とし、規則セット lishogi、最大 4,096 手の elo モードで対局する。
  延長測定では build_alphabeta_resume_command で同じ実行ディレクトリを target_pairs（400 ペア）まで再開する。
- 保留判定（fixed_eval_hold、inspect_fixed_eval）: エンジン異常または反則負けが1件以上ある場合、有効ペアが0件の場合、
  破棄ペア率が max_discarded_ratio（既定 5%）を超える場合、または有効ペアの得点率が [min_score_rate, max_score_rate]
  （既定 [10%, 90%]）の外にある場合は、比較の感度不足または異常とみなして分岐を保留（held）にする。
- 対応のあるブートストラップ区間（paired_bootstrap_vs_control、select_top_branches_for_extension）: 同一の開始局面番号と
  opening を持つペアごとに control-1 との得点差をとり、反復 10,000 回と線形補間分位点で 95% 信頼区間を求める。
  手数上限による破棄の偏りを点検できるよう、両方有効なペア（valid_both）、片側破棄を0点とみなした区間
  （discarded_as_losses）、および1点とみなした区間（discarded_as_wins）の3種を算出する。valid_both の上端が負の分岐は
  dropped とし、保留でも dropped でもなく control-1 と control-2 の両方の得点率を上回る候補から得点率上位を選ぶ。
- 推論環境変数の抽出（extract_inference_env、validate_inference_env、build_inference_subprocess_env）:
  tools/train/zero/env.sh を最小環境で読み込み、絶対パスの通常ファイルである ORT_DYLIB_PATH と実在する3ディレクトリからなる
  LD_LIBRARY_PATH を検証して取り出す。測定子プロセスには ORT_DYLIB_PATH を上書きし、LD_LIBRARY_PATH は抽出した3ディレクトリの
  後ろに既存の LD_LIBRARY_PATH（存在する場合）を連結して渡し、対局ハーネスの commit: ビルドを妨げないよう PATH や
  RUSTUP_TOOLCHAIN は変更しない。
"""
from dataclasses import dataclass
from fractions import Fraction
from hashlib import file_digest
import json
import os
from pathlib import Path
import random
import subprocess
from typing import Sequence

MCTS_COMMIT = "8e419486e7cf5c93bbefb4f856bc203f2213cd21"
ALPHABETA_COMMIT = "45d5db5498e1739b2307b3719891a1eec24f7fbd"


def build_alphabeta_match_command(*, harness, run_dir, net_path, seed, pairs, concurrency=4,
                                 mcts_commit=MCTS_COMMIT, alphabeta_commit=ALPHABETA_COMMIT,
                                 mcts_simulations=800, nn_batch_size=16, alphabeta_nodes=500,
                                 max_ply=4096, nn_cache_dir=None):
    cache_dir = Path(run_dir).parent / "trt-cache" if nn_cache_dir is None else Path(nn_cache_dir)
    return [
        "compute", str(harness), "match", "run", "--run-dir", str(run_dir), "--seed", str(seed),
        "--candidate", f"commit:{mcts_commit}", "--candidate-args", "--search mcts",
        "--candidate-option", f"NnModel={net_path}", "--candidate-option", f"NnBatchSize={nn_batch_size}",
        "--candidate-option", f"NnCacheDir={cache_dir}",
        "--candidate-limit", f"nodes={mcts_simulations}", "--baseline", f"commit:{alphabeta_commit}",
        "--baseline-args", "--rules lishogi", "--baseline-limit", f"nodes={alphabeta_nodes}",
        "--rules", "lishogi", "--max-ply", str(max_ply), "--concurrency", str(concurrency),
        "elo", "--pairs", str(pairs),
    ]


def build_alphabeta_resume_command(*, harness, run_dir, target_pairs):
    return ["compute", str(harness), "match", "run", "--resume", str(run_dir), "--target-pairs", str(target_pairs)]


@dataclass(frozen=True)
class PairScore:
    pair_number: int
    opening: dict
    score: float | None


@dataclass(frozen=True)
class FixedEvalSummary:
    pairs: tuple[PairScore, ...]
    attempted_pairs: int
    valid_pairs: int
    discarded_pairs: int
    engine_failures: int
    score_rate: float
    held: bool
    hold_reason: str | None


def validate_eval_manifest(path: Path, *, expected_seed=None, expected_mcts_commit=None,
                           expected_alphabeta_commit=None, expected_net_path=None,
                           expected_mcts_simulations=800, expected_nn_batch_size=16,
                           expected_alphabeta_nodes=500, expected_max_ply=4096,
                           require_identities=False):
    manifest = json.loads(path.read_text(encoding="utf-8"))
    if not isinstance(manifest, dict) or not isinstance(manifest.get("mode"), dict):
        raise ValueError("invalid fixed evaluation manifest")
    try:
        seed = manifest["seed"]
        if type(seed) is not int or expected_seed is not None and seed != expected_seed:
            raise ValueError("fixed evaluation seed mismatch")
        if manifest["rules_source"] != "lishogi" or manifest["max_ply"] != expected_max_ply:
            raise ValueError("fixed evaluation rules or maximum ply mismatch")
        for side, commit, nodes in (
            ("candidate", expected_mcts_commit, expected_mcts_simulations),
            ("baseline", expected_alphabeta_commit, expected_alphabeta_nodes),
        ):
            engine = manifest[side]
            identity = engine["identity"]
            if not isinstance(identity, dict) or commit is not None and identity.get("hash") != commit:
                raise ValueError(f"fixed evaluation {side} identity mismatch")
            if engine["limit"]["nodes"] != nodes:
                raise ValueError(f"fixed evaluation {side} node limit mismatch")
        candidate = manifest["candidate"]
        options = candidate["options"]
        if ["NnBatchSize", str(expected_nn_batch_size)] not in options:
            raise ValueError("fixed evaluation batch size mismatch")
        if expected_net_path is not None:
            network = Path(expected_net_path)
            if ["NnModel", str(network)] not in options:
                raise ValueError("fixed evaluation network path mismatch")
            if require_identities and network.is_file():
                with network.open("rb") as source:
                    digest = file_digest(source, "sha256").hexdigest()
                if candidate["network_sha256"] != digest:
                    raise ValueError("fixed evaluation network SHA-256 mismatch")
    except (KeyError, TypeError) as error:
        raise ValueError("invalid fixed evaluation provenance") from error


def fixed_eval_hold(*, failures: int, valid: int, discarded: int, rate: Fraction,
                    max_discarded_ratio: float, min_score_rate: float,
                    max_score_rate: float) -> tuple[bool, str | None]:
    """Decide whether to hold an evaluation, returning the first applicable reason."""
    reason = None
    if failures:
        reason = f"{failures} engine failures or forfeits"
    elif not valid:
        reason = "no valid pairs"
    elif Fraction(discarded, valid + discarded) > Fraction(str(max_discarded_ratio)):
        reason = "discarded pair ratio exceeds limit"
    elif not Fraction(str(min_score_rate)) <= rate <= Fraction(str(max_score_rate)):
        reason = "score rate outside evaluation range"
    return reason is not None, reason


def inspect_fixed_eval(run_dir: Path, *, max_discarded_ratio=0.05, min_score_rate=0.10,
                       max_score_rate=0.90, expected_seed=None, expected_mcts_commit=None,
                       expected_alphabeta_commit=None, expected_net_path=None,
                       expected_mcts_simulations=800, expected_nn_batch_size=16,
                       expected_alphabeta_nodes=500, expected_max_ply=4096) -> FixedEvalSummary:
    def read(path):
        return json.loads(path.read_text(encoding="utf-8"))

    validate_eval_manifest(run_dir / "manifest.json", expected_seed=expected_seed,
                           expected_mcts_commit=expected_mcts_commit,
                           expected_alphabeta_commit=expected_alphabeta_commit,
                           expected_net_path=expected_net_path,
                           expected_mcts_simulations=expected_mcts_simulations,
                           expected_nn_batch_size=expected_nn_batch_size,
                           expected_alphabeta_nodes=expected_alphabeta_nodes,
                           expected_max_ply=expected_max_ply)
    summary = read(run_dir / "summary.json")
    if summary["invocation_active"] is not False:
        raise ValueError("fixed evaluation invocation is active")
    pairs = []
    failures = valid = points = 0
    for path in sorted((run_dir / "pairs").glob("*.json")):
        pair = read(path)
        category = pair["category"]
        if category is not None:
            if type(category) is not int or not 0 <= category <= 4:
                raise ValueError(f"invalid pair category: {path}")
            valid += 1
            points += category
        failures += sum(game["termination"]["kind"] in ("forfeit", "engine_failure")
                        for game in pair["games"])
        pairs.append(PairScore(pair["pair_number"], pair["opening"],
                               None if category is None else category / 4))
    attempted = len(pairs)
    discarded = attempted - valid
    rate = Fraction(points, 4 * valid) if valid else Fraction(0)
    held, reason = fixed_eval_hold(
        failures=failures, valid=valid, discarded=discarded, rate=rate,
        max_discarded_ratio=max_discarded_ratio, min_score_rate=min_score_rate, max_score_rate=max_score_rate,
    )
    return FixedEvalSummary(tuple(pairs), attempted, valid, discarded, failures, float(rate), held, reason)


@dataclass(frozen=True)
class BootstrapInterval:
    pair_count: int
    mean: float
    lower: float
    upper: float


@dataclass(frozen=True)
class PairedBootstrapComparison:
    valid_both: BootstrapInterval
    discarded_as_losses: BootstrapInterval
    discarded_as_wins: BootstrapInterval

    @property
    def dropped(self):
        return self.valid_both.upper < 0


_BOOTSTRAP_REPLICATES = 10_000


def bootstrap_means(values, *, seed, replicates=_BOOTSTRAP_REPLICATES):
    """Draw one sample mean per replicate, reusing the input sample size."""
    rng = random.Random(seed)
    count = len(values)
    return [sum(rng.choices(values, k=count)) / count for _ in range(replicates)]


def interpolated_quantile(sorted_values, probability):
    """Evaluate a quantile of sorted values by linear interpolation."""
    last = len(sorted_values) - 1
    index = probability * last
    lower = int(index)
    return sorted_values[lower] + (sorted_values[min(lower + 1, last)] - sorted_values[lower]) * (index - lower)


def paired_bootstrap_vs_control(candidate, control1, *, seed, replicates=_BOOTSTRAP_REPLICATES):
    if len(candidate.pairs) != len(control1.pairs):
        raise ValueError("pair opening or number mismatch")
    valid, losses, wins = [], [], []
    for left, right in zip(candidate.pairs, control1.pairs, strict=True):
        if left.pair_number != right.pair_number or left.opening != right.opening:
            raise ValueError("pair opening or number mismatch")
        a, b = left.score, right.score
        if a is not None and b is not None:
            valid.append(a - b)
        if a is not None or b is not None:
            losses.append((0 if a is None else a) - (0 if b is None else b))
            wins.append((1 if a is None else a) - (1 if b is None else b))

    if replicates < 1 or not valid:
        raise ValueError("bootstrap requires valid paired scores and positive replicates")

    def interval(values):
        count = len(values)
        means = bootstrap_means(values, seed=seed, replicates=replicates)
        means.sort()
        return BootstrapInterval(count, sum(values) / count,
                                 interpolated_quantile(means, 0.025), interpolated_quantile(means, 0.975))

    return PairedBootstrapComparison(interval(valid), interval(losses), interval(wins))


def has_started_ranking_invocation(run_dir: Path, *, ranking_pairs: int) -> bool:
    invocations_path = run_dir / "invocations.json"
    if not invocations_path.is_file():
        return False
    history = json.loads(invocations_path.read_text(encoding="utf-8"))
    if (not isinstance(history, list)
            or any(not isinstance(item, dict) or type(item.get("target_pairs")) is not int
                   for item in history)):
        raise ValueError(f"invalid invocations history: {invocations_path}")
    return any(item["target_pairs"] >= ranking_pairs for item in history)


def select_top_branches_for_extension(*, control1, control2, candidates: Sequence, limit=2):
    if control1.held or control2.held:
        raise ValueError("both controls must pass evaluation")
    threshold = max(control1.score_rate, control2.score_rate)
    ranked = sorted((-ev.score_rate, branch_id) for branch_id, ev, ci in candidates
                    if not ev.held and not ci.dropped and ev.score_rate > threshold)
    return [branch_id for _, branch_id in ranked[:limit]]


def extract_inference_env(env_sh_path):
    env = {"PATH": os.defpath}
    try:
        result = subprocess.run(
            ["bash", "-ec", 'source "$1"; printf "%s\\0" "$ORT_DYLIB_PATH" "$LD_LIBRARY_PATH"',
             "bash", str(env_sh_path.resolve())],
            env=env, stdin=subprocess.DEVNULL, timeout=15, capture_output=True, text=True, check=True,
        )
    except (OSError, subprocess.SubprocessError) as error:
        raise ValueError(f"failed to load inference environment from {env_sh_path}: {error}") from error
    ort, libraries, _ = result.stdout.split("\0")
    return {"ort_dylib_path": ort, "required_ld_dirs": libraries.split(":")}


def validate_inference_env(inference_env):
    ort = Path(inference_env["ort_dylib_path"])
    if not ort.is_absolute() or not ort.is_file():
        raise ValueError(f"ORT_DYLIB_PATH is not an absolute library path: {ort}")
    directories = inference_env["required_ld_dirs"]
    if len(directories) != 3 or any(not Path(path).is_absolute() or not Path(path).is_dir()
                                    for path in directories):
        raise ValueError(f"required LD_LIBRARY_PATH directories are invalid: {directories}")


def build_inference_subprocess_env(base_env, inference_env):
    directories = list(inference_env["required_ld_dirs"])
    if base_env.get("LD_LIBRARY_PATH"):
        directories.append(base_env["LD_LIBRARY_PATH"])
    return dict(base_env, ORT_DYLIB_PATH=inference_env["ort_dylib_path"],
                LD_LIBRARY_PATH=":".join(directories))
