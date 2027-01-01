"""改善の種別の定義ファイル（scripts/loop/kinds/*.toml）を読み込み検証する。

種別定義は、無人で試す改善の対象ごとに次の共通項目と進め方別の設定を持つ。
- name: 種別の識別子（一意な空でない文字列）。
- order: 1回のループ実行の中で進める順序（重複しない正の整数）。
- strategy: 実行器が実装する4つの進め方のいずれか。
  - single_gate: 改良案を1件ずつ段階ゲート（STC -> LTC）にかけ、採用ならループのブランチへ進める（strength）。
  - stacked_gate: 探索結果を変えない変更を bench_compare.py の一致と親との交互測定で選別して種別用ブランチに積み、
    累積の速度向上が閾値以上かつ残り時間が足りるときに積んだ全体を段階ゲートにかける（speed）。
  - stacked_review: 探索結果の一致、テスト、および速度維持を満たす変更を件数上限まで種別用ブランチに積み、
    無人では採用せず開発者のレビューへ回す（cleanup）。
  - training_branch: コードコミットを作らず、共通の親ネットから同じサイクル数の分岐学習を借用機で回し、
    固定の αβ 探索との対局で選別および順位づけを行う（training）。
- commit_types: 許可する Conventional Commits の型一覧（コード種別では空でない配列、training_branch では空配列）。
- allowed_paths / excluded_paths: 変更を許可するパス（末尾 / はディレクトリ接頭辞、それ以外は完全一致）と除外パス。
  allowed_paths はコード種別では空でない配列、training_branch では空配列とする。
- forbid_time_params_in: Time で始まる時間管理パラメータの宣言変更、値変更、および追加行からの参照を禁じるパス。

進め方別の必須設定は次のとおりである。
- single_gate: stc_max_pairs、ltc_initial_max_pairs、ltc_extend_step_pairs、max_resource_ratio（>= 1）。
- stacked_gate: 上の4項目に加え、bench_rounds、max_parent_nps_width、min_cumulative_nps_gain、
  min_remaining_gate_hours。
- stacked_review: bench_rounds、max_parent_nps_width、min_baseline_nps_ratio（> 0）、max_kept_commits。
- training_branch: 親データとサイクル設定（base_cycles_dir、branch_from、cycles_per_branch、
  estimated_branch_hours、disk_gb >= 100、max_branches_per_session <= 3）、評価と順位づけの固定条件
  （screening_pairs <= ranking_pairs、top_branches_to_extend <= 2、max_discarded_pair_ratio、
  min_eval_score_rate < max_eval_score_rate、zero_eval と一致する mcts_commit / alphabeta_commit /
  mcts_simulations=800 / mcts_nn_batch_size=16 / alphabeta_nodes=500 / eval_max_ply=4096、および
  mcts_eval_concurrency）、Colab 継続設定（colab_max_sessions_per_branch、colab_session_limit_hours、
  colab_session_stop_margin_minutes、および L4 / A100 / G4 の各機種に正の有限値 cycle_minutes /
  max_cu_per_hour / setup_minutes をそろえた colab_profiles）、ならびに比較基準となる control_settings。

学習系列の候補分岐が上書きできる項目は TRAINING_TUNABLES（batch_size、micro_batch_size、
sample_multiplier、replay_buffer_games、simulations、lr、momentum、weight_decay、clip_grad_norm、
value_lambda、lr_schedule、weight_decay_targets）に限る。
"""

from dataclasses import dataclass
from enum import StrEnum
from math import isfinite
from pathlib import Path
import re
import tomllib

if __package__:
    from . import zero_eval
else:
    import zero_eval


class KindConfigError(ValueError):
    pass


class Strategy(StrEnum):
    TRAINING_BRANCH = "training_branch"
    SINGLE_GATE = "single_gate"
    STACKED_GATE = "stacked_gate"
    STACKED_REVIEW = "stacked_review"


@dataclass(frozen=True)
class Kind:
    name: str
    order: int
    strategy: Strategy
    commit_types: tuple[str, ...]
    allowed_paths: tuple[str, ...]
    excluded_paths: tuple[str, ...]
    forbid_time_params_in: tuple[str, ...]
    settings: dict[str, object]


def load_kind_file(path: Path) -> Kind:
    try:
        with path.open("rb") as source:
            values = tomllib.load(source)
        name = values.pop("name")
        order = values.pop("order")
        strategy = Strategy(values.pop("strategy"))
        if not isinstance(name, str) or not name or type(order) is not int or order < 1:
            raise ValueError("name and positive integer order are required")
        rules = {}
        for key in ("commit_types", "allowed_paths", "excluded_paths", "forbid_time_params_in"):
            code_rule = key in ("commit_types", "allowed_paths")
            nonempty = code_rule and strategy != Strategy.TRAINING_BRANCH
            entries = values.pop(key)
            if (
                not isinstance(entries, list)
                or nonempty and not entries
                or code_rule and not nonempty and entries
                or any(not isinstance(entry, str) or not entry for entry in entries)
            ):
                raise ValueError(f"invalid {key}")
            rules[key] = tuple(entries)
        if strategy == Strategy.TRAINING_BRANCH:
            _validate_training_kind(values)
            return Kind(name, order, strategy, settings=values, **rules)
        integers = {"stc_max_pairs", "ltc_initial_max_pairs", "ltc_extend_step_pairs"}
        minimums = {"max_resource_ratio": 1}
        if strategy != Strategy.SINGLE_GATE:
            integers.add("bench_rounds")
            minimums["max_parent_nps_width"] = 0
        if strategy == Strategy.STACKED_GATE:
            minimums.update(min_cumulative_nps_gain=0, min_remaining_gate_hours=0)
        if strategy == Strategy.STACKED_REVIEW:
            integers = {"bench_rounds", "max_kept_commits"}
            minimums = {"max_parent_nps_width": 0, "min_baseline_nps_ratio": 0}
        unknown = values.keys() - integers - minimums.keys()
        if unknown:
            raise ValueError(f"unknown keys: {', '.join(sorted(unknown))}")
        for key in sorted(integers):
            if type(values[key]) is not int or values[key] < 1:
                raise ValueError(f"{key} must be a positive integer")
        for key, minimum in minimums.items():
            value = values[key]
            if (type(value) not in (int, float) or not isfinite(value) or value < minimum
                    or key == "min_baseline_nps_ratio" and value == 0):
                raise ValueError(f"invalid {key}")
        return Kind(name, order, strategy, settings=values, **rules)
    except (OSError, KeyError, ValueError, TypeError, OverflowError) as error:
        raise KindConfigError(f"{path}: {error}") from error


def load_kinds_dir(path: Path) -> list[Kind]:
    kinds = sorted((load_kind_file(file) for file in path.glob("*.toml")), key=lambda kind: kind.order)
    if not kinds:
        raise KindConfigError(f"{path}: no kind definitions")
    if len({kind.order for kind in kinds}) != len(kinds):
        raise KindConfigError(f"{path}: duplicate kind order")
    if len({kind.name for kind in kinds}) != len(kinds):
        raise KindConfigError(f"{path}: duplicate kind name")
    return kinds


TRAINING_INTS = {"batch_size", "micro_batch_size", "sample_multiplier", "replay_buffer_games", "simulations"}
TRAINING_NUMBERS = {"lr", "momentum", "weight_decay", "clip_grad_norm", "value_lambda"}
TRAINING_ENUMS = {"lr_schedule": ("constant", "cosine"), "weight_decay_targets": ("all", "weights")}
TRAINING_TUNABLES = TRAINING_INTS | TRAINING_NUMBERS | TRAINING_ENUMS.keys()


def validate_training_settings(settings):
    for key in TRAINING_INTS:
        if type(settings[key]) is not int or settings[key] <= 0:
            raise ValueError(f"{key} must be a positive integer")
    for key in TRAINING_NUMBERS:
        value = settings[key]
        if type(value) not in (int, float) or not isfinite(value) or value <= 0:
            raise ValueError(f"{key} must be positive and finite")
    if settings["momentum"] >= 1 or settings["value_lambda"] > 1:
        raise ValueError("momentum or value_lambda exceeds its range")
    for key, choices in TRAINING_ENUMS.items():
        if settings[key] not in choices:
            raise ValueError(f"invalid {key}")
    if settings["batch_size"] % settings["micro_batch_size"]:
        raise ValueError("batch_size must be divisible by micro_batch_size")


def _validate_training_kind(values):
    integers = {
        "colab_max_sessions_per_branch", "branch_from", "cycles_per_branch", "disk_gb", "max_branches_per_session",
        "screening_pairs", "ranking_pairs", "top_branches_to_extend", "mcts_simulations",
        "mcts_nn_batch_size", "mcts_eval_concurrency", "alphabeta_nodes", "eval_max_ply",
    }
    strings = {"base_cycles_dir", "mcts_commit", "alphabeta_commit"}
    fractions = {"max_discarded_pair_ratio", "min_eval_score_rate", "max_eval_score_rate"}
    durations = {"estimated_branch_hours", "colab_session_limit_hours", "colab_session_stop_margin_minutes"}
    if values.keys() != integers | strings | fractions | durations | {"control_settings", "colab_profiles"}:
        raise ValueError("invalid training kind fields")
    for key in integers:
        if type(values[key]) is not int or values[key] < 1:
            raise ValueError(f"{key} must be a positive integer")
    for key in strings:
        if not isinstance(values[key], str) or not values[key].strip():
            raise ValueError(f"{key} must be a nonblank string")
    for key in ("mcts_commit", "alphabeta_commit"):
        if not re.fullmatch(r"[0-9a-f]{40}", values[key]):
            raise ValueError(f"{key} must be a full lowercase commit hash")
    if values["disk_gb"] < 100:
        raise ValueError("training requires at least 100 GB of disk")
    pinned = dict(mcts_commit=zero_eval.MCTS_COMMIT, alphabeta_commit=zero_eval.ALPHABETA_COMMIT,
                  mcts_simulations=800, mcts_nn_batch_size=16, alphabeta_nodes=500, eval_max_ply=4096)
    for key, expected in pinned.items():
        if values[key] != expected:
            raise ValueError(f"{key} must be {expected}")
    if values["max_branches_per_session"] > 3 or values["top_branches_to_extend"] > 2:
        raise ValueError("training submission or extension limit exceeded")
    for key in fractions | durations:
        value = values[key]
        if type(value) not in (int, float) or not isfinite(value) or value <= 0 or key in fractions and value >= 1:
            raise ValueError(f"invalid {key}")
    if values["min_eval_score_rate"] >= values["max_eval_score_rate"]:
        raise ValueError("invalid evaluation score range")
    if values["ranking_pairs"] < values["screening_pairs"]:
        raise ValueError("ranking pairs must cover screening pairs")
    if not isinstance(values["control_settings"], dict):
        raise ValueError("control_settings must be a table")
    validate_training_settings(values["control_settings"])

    profiles = values["colab_profiles"]
    if not isinstance(profiles, dict) or profiles.keys() != {"L4", "A100", "G4"}:
        raise ValueError("Colab profiles must specify L4, A100, and G4")
    for gpu, profile in profiles.items():
        if (not isinstance(profile, dict)
                or profile.keys() != {"cycle_minutes", "max_cu_per_hour", "setup_minutes"}
                or any(type(value) not in (int, float) or not isfinite(value) or value <= 0
                       for value in profile.values())):
            raise ValueError(f"invalid Colab profile: {gpu}")
