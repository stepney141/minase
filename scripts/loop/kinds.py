"""Load the definitions that govern improvement proposals."""

from dataclasses import dataclass
from enum import StrEnum
from math import isfinite
from pathlib import Path
import tomllib


class KindConfigError(ValueError):
    pass


class Strategy(StrEnum):
    SINGLE_GATE = "single_gate"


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
            nonempty = key in ("commit_types", "allowed_paths")
            entries = values.pop(key)
            if (
                not isinstance(entries, list)
                or nonempty and not entries
                or any(not isinstance(entry, str) or not entry for entry in entries)
            ):
                raise ValueError(f"invalid {key}")
            rules[key] = tuple(entries)
        integers = {"stc_max_pairs", "ltc_initial_max_pairs", "ltc_extend_step_pairs"}
        unknown = values.keys() - integers - {"max_resource_ratio"}
        if unknown:
            raise ValueError(f"unknown keys: {', '.join(sorted(unknown))}")
        for key in sorted(integers):
            if type(values[key]) is not int or values[key] < 1:
                raise ValueError(f"{key} must be a positive integer")
        ratio = values["max_resource_ratio"]
        if type(ratio) not in (int, float) or not isfinite(ratio) or ratio < 1:
            raise ValueError("invalid max_resource_ratio")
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
