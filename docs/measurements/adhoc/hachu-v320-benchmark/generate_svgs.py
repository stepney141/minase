#!/usr/bin/env python3
"""Generate light and dark SVG charts for the HaChu vs. minase v3.2.0 README benchmarks."""

import json
import math
from pathlib import Path

ROOT = Path(__file__).resolve().parents[4]
ASSETS_DIR = ROOT / "docs" / "assets"
NPS_JSON = Path(__file__).resolve().parent / "nps_results.json"

THEMES = {
    "light": {
        "bg": "#ffffff",
        "border": "#d0d7de",
        "text": "#1f2328",
        "muted": "#59636e",
        "grid": "#eaeef2",
        "axis": "#8c959f",
        "ref_line": "#cf222e",
        "minase": "#0969da",
        "minase_light": "#218bff",
        "hachu": "#6e7781",
        "ci_stroke": "#1f2328",
    },
    "dark": {
        "bg": "#0d1117",
        "border": "#30363d",
        "text": "#e6edf3",
        "muted": "#8b949e",
        "grid": "#21262d",
        "axis": "#6e7681",
        "ref_line": "#f85149",
        "minase": "#58a6ff",
        "minase_light": "#79c0ff",
        "hachu": "#8b949e",
        "ci_stroke": "#e6edf3",
    },
}

STRENGTH_ROWS = [
    {
        "label": "1/1 (Equal)",
        "sub": "60s + 1s",
        "pent": [0, 0, 0, 0, 100],
        "elo_text": "200–0–0",
    },
    {
        "label": "1/16 time",
        "sub": "3.75s + 0.062s",
        "pent": [0, 0, 3, 0, 97],
        "elo_text": "+727 Elo",
    },
    {
        "label": "1/32 time",
        "sub": "1.875s + 0.031s",
        "pent": [1, 0, 16, 0, 83],
        "elo_text": "+402 Elo",
    },
    {
        "label": "1/64 time",
        "sub": "0.937s + 0.016s",
        "pent": [15, 0, 54, 0, 31],
        "elo_text": "+56 Elo",
    },
]


def paired_win_rate_ci(pent: list[int]) -> tuple[float, float, float]:
    n = sum(pent)
    scores = [0.0, 0.25, 0.5, 0.75, 1.0]
    mean = sum(c * x for c, x in zip(pent, scores)) / n
    var = sum(c * (x - mean) ** 2 for c, x in zip(pent, scores)) / (n - 1)
    se = math.sqrt(var / n)
    lo = max(0.0, mean - 1.959964 * se)
    hi = min(1.0, mean + 1.959964 * se)
    return mean * 100.0, lo * 100.0, hi * 100.0


def load_nps_means() -> dict[tuple[str, int], float]:
    data = json.loads(NPS_JSON.read_text())
    buckets: dict[tuple[str, int], list[float]] = {}
    for run in data["runs"]:
        key = (run["engine"], int(run["threads"]))
        buckets.setdefault(key, []).append(float(run["nps"]))
    return {k: sum(v) / len(v) for k, v in buckets.items()}


def svg_header(w: int, h: int, theme: dict[str, str], title: str) -> str:
    return (
        f'<svg xmlns="http://www.w3.org/2000/svg" width="{w}" height="{h}" '
        f'viewBox="0 0 {w} {h}" role="img" aria-label="{title}">\n'
        f'  <style>\n'
        f'    text {{ font-family: -apple-system, BlinkMacSystemFont, "Segoe UI", Helvetica, Arial, sans-serif; }}\n'
        f'  </style>\n'
        f'  <rect x="0.5" y="0.5" width="{w - 1}" height="{h - 1}" rx="10" '
        f'fill="{theme["bg"]}" stroke="{theme["border"]}" />\n'
    )


def render_strength_svg(theme_name: str) -> str:
    t = THEMES[theme_name]
    w, h = 760, 345
    plot_x = 152
    plot_w = 450
    plot_y = 84
    plot_h = 196
    row_h = plot_h / len(STRENGTH_ROWS)
    bar_h = 28

    parts = [svg_header(w, h, t, "Strength vs. HaChu under Time Odds")]
    parts.append(
        f'  <text x="24" y="34" font-size="17" font-weight="600" fill="{t["text"]}">'
        f'Strength vs. HaChu under Time Odds</text>\n'
    )
    parts.append(
        f'  <text x="24" y="54" font-size="12.5" fill="{t["muted"]}">'
        f'minase v3.2.0 (NNUE, 1 thread) vs. HaChu 0.21 (60s + 1s, 1 thread) · 100 pairs (200 games) each</text>\n'
    )

    # Vertical grid lines (0%, 25%, 50%, 75%, 100%)
    for pct in [0, 25, 50, 75, 100]:
        gx = plot_x + plot_w * (pct / 100.0)
        if pct == 50:
            parts.append(
                f'  <line x1="{gx:.1f}" y1="{plot_y - 4}" x2="{gx:.1f}" y2="{plot_y + plot_h}" '
                f'stroke="{t["ref_line"]}" stroke-width="1.25" stroke-dasharray="4 3" opacity="0.85" />\n'
            )
            parts.append(
                f'  <text x="{gx:.1f}" y="{plot_y - 10}" text-anchor="middle" font-size="11" '
                f'font-weight="600" fill="{t["ref_line"]}">50% (Equal)</text>\n'
            )
        else:
            parts.append(
                f'  <line x1="{gx:.1f}" y1="{plot_y}" x2="{gx:.1f}" y2="{plot_y + plot_h}" '
                f'stroke="{t["grid"]}" stroke-width="1" />\n'
            )
        parts.append(
            f'  <text x="{gx:.1f}" y="{plot_y + plot_h + 18}" text-anchor="middle" font-size="11.5" '
            f'fill="{t["muted"]}">{pct}%</text>\n'
        )

    # Base axis line
    parts.append(
        f'  <line x1="{plot_x}" y1="{plot_y}" x2="{plot_x}" y2="{plot_y + plot_h}" '
        f'stroke="{t["axis"]}" stroke-width="1" />\n'
    )

    # Bars
    for idx, row in enumerate(STRENGTH_ROWS):
        mean, lo, hi = paired_win_rate_ci(row["pent"])
        cy = plot_y + (idx + 0.5) * row_h
        by = cy - bar_h / 2.0
        bw = plot_w * (mean / 100.0)

        # Left labels
        parts.append(
            f'  <text x="{plot_x - 12}" y="{cy - 2:.1f}" text-anchor="end" font-size="13" '
            f'font-weight="600" fill="{t["text"]}">{row["label"]}</text>\n'
        )
        parts.append(
            f'  <text x="{plot_x - 12}" y="{cy + 13:.1f}" text-anchor="end" font-size="11" '
            f'fill="{t["muted"]}">{row["sub"]}</text>\n'
        )

        # Bar rect
        parts.append(
            f'  <rect x="{plot_x}" y="{by:.1f}" width="{bw:.1f}" height="{bar_h}" rx="4" '
            f'fill="{t["minase"]}" opacity="0.90" />\n'
        )

        # Error bar for 95% CI when variance > 0
        if hi > lo:
            x_lo = plot_x + plot_w * (lo / 100.0)
            x_hi = plot_x + plot_w * (hi / 100.0)
            parts.append(
                f'  <line x1="{x_lo:.1f}" y1="{cy:.1f}" x2="{x_hi:.1f}" y2="{cy:.1f}" '
                f'stroke="{t["ci_stroke"]}" stroke-width="1.6" />\n'
            )
            parts.append(
                f'  <line x1="{x_lo:.1f}" y1="{cy - 5:.1f}" x2="{x_lo:.1f}" y2="{cy + 5:.1f}" '
                f'stroke="{t["ci_stroke"]}" stroke-width="1.6" />\n'
            )
            parts.append(
                f'  <line x1="{x_hi:.1f}" y1="{cy - 5:.1f}" x2="{x_hi:.1f}" y2="{cy + 5:.1f}" '
                f'stroke="{t["ci_stroke"]}" stroke-width="1.6" />\n'
            )

        # Right value labels
        label_x = plot_x + plot_w + 14
        parts.append(
            f'  <text x="{label_x}" y="{cy - 1:.1f}" font-size="13" font-weight="600" '
            f'fill="{t["text"]}">{mean:.1f}%</text>\n'
        )
        parts.append(
            f'  <text x="{label_x}" y="{cy + 14:.1f}" font-size="11.5" '
            f'fill="{t["muted"]}">{row["elo_text"]}</text>\n'
        )

    # Footer
    parts.append(
        f'  <text x="24" y="{h - 14}" font-size="11" fill="{t["muted"]}">'
        f'Rules: L1,L3,P0,P5,P6,R2,E1,E2 (HaChu default) · Hash: 256 MB · Error bars: paired 95% CI</text>\n'
    )
    parts.append("</svg>\n")
    return "".join(parts)


def render_nps_svg(theme_name: str, means: dict[tuple[str, int], float]) -> str:
    t = THEMES[theme_name]
    w, h = 760, 360
    plot_x = 200
    plot_w = 405
    plot_y = 76
    plot_h = 220

    m1 = means[("minase", 1)]
    rows = [
        ("HaChu 0.21", "1 thread · handcrafted", means[("hachu", 1)], t["hachu"], ""),
        ("minase v3.2.0", "1 thread · NNUE", m1, t["minase"], "1.00×"),
        ("minase v3.2.0", "4 threads · NNUE", means[("minase", 4)], t["minase"], f"{means[('minase', 4)] / m1:.2f}×"),
        ("minase v3.2.0", "8 threads · NNUE", means[("minase", 8)], t["minase"], f"{means[('minase', 8)] / m1:.2f}×"),
        ("minase v3.2.0", "16 threads · NNUE", means[("minase", 16)], t["minase"], f"{means[('minase', 16)] / m1:.2f}×"),
    ]
    max_nps = 14_000_000.0
    row_h = plot_h / len(rows)
    bar_h = 26

    parts = [svg_header(w, h, t, "Search Speed (Nodes per Second)")]
    parts.append(
        f'  <text x="24" y="34" font-size="17" font-weight="600" fill="{t["text"]}">'
        f'Search Speed (Nodes per Second)</text>\n'
    )
    parts.append(
        f'  <text x="24" y="54" font-size="12.5" fill="{t["muted"]}">'
        f'15 canonical positions · 256 MB hash · Intel Core Ultra 7 265KF (20 cores)</text>\n'
    )

    # Vertical grid lines (0M to 14M step 2M)
    for m in range(0, 15, 2):
        gx = plot_x + plot_w * (m * 1_000_000.0 / max_nps)
        parts.append(
            f'  <line x1="{gx:.1f}" y1="{plot_y}" x2="{gx:.1f}" y2="{plot_y + plot_h}" '
            f'stroke="{t["grid"]}" stroke-width="1" />\n'
        )
        parts.append(
            f'  <text x="{gx:.1f}" y="{plot_y + plot_h + 18}" text-anchor="middle" font-size="11.5" '
            f'fill="{t["muted"]}">{m}M</text>\n'
        )

    parts.append(
        f'  <line x1="{plot_x}" y1="{plot_y}" x2="{plot_x}" y2="{plot_y + plot_h}" '
        f'stroke="{t["axis"]}" stroke-width="1" />\n'
    )

    # Separator line between HaChu and minase
    sep_y = plot_y + row_h
    parts.append(
        f'  <line x1="24" y1="{sep_y:.1f}" x2="{w - 24}" y2="{sep_y:.1f}" '
        f'stroke="{t["grid"]}" stroke-width="1" stroke-dasharray="3 3" />\n'
    )

    for idx, (label, sub, nps, color, scale_text) in enumerate(rows):
        cy = plot_y + (idx + 0.5) * row_h
        by = cy - bar_h / 2.0
        bw = plot_w * (nps / max_nps)

        parts.append(
            f'  <text x="{plot_x - 12}" y="{cy - 2:.1f}" text-anchor="end" font-size="13" '
            f'font-weight="600" fill="{t["text"]}">{label}</text>\n'
        )
        parts.append(
            f'  <text x="{plot_x - 12}" y="{cy + 13:.1f}" text-anchor="end" font-size="11" '
            f'fill="{t["muted"]}">{sub}</text>\n'
        )
        parts.append(
            f'  <rect x="{plot_x}" y="{by:.1f}" width="{bw:.1f}" height="{bar_h}" rx="4" '
            f'fill="{color}" opacity="0.90" />\n'
        )

        val_x = plot_x + bw + 10
        nps_m = nps / 1_000_000.0
        if scale_text:
            parts.append(
                f'  <text x="{val_x:.1f}" y="{cy + 4.5:.1f}" font-size="12.5" font-weight="600" '
                f'fill="{t["text"]}">{nps_m:.2f}M '
                f'<tspan font-weight="400" fill="{t["muted"]}">({scale_text})</tspan></text>\n'
            )
        else:
            parts.append(
                f'  <text x="{val_x:.1f}" y="{cy + 4.5:.1f}" font-size="12.5" font-weight="600" '
                f'fill="{t["text"]}">{nps_m:.2f}M</text>\n'
            )

    parts.append(
        f'  <text x="24" y="{h - 14}" font-size="11" fill="{t["muted"]}">'
        f'Mean of 2 runs · Rules: L1,L3,P0,P5,P6,R2,E1,E2 · Equivalent node-count definitions (scaling vs. minase 1T)</text>\n'
    )
    parts.append("</svg>\n")
    return "".join(parts)


def main() -> None:
    ASSETS_DIR.mkdir(parents=True, exist_ok=True)
    means = load_nps_means()
    for theme in ("light", "dark"):
        (ASSETS_DIR / f"benchmark-hachu-strength-{theme}.svg").write_text(
            render_strength_svg(theme), encoding="utf-8"
        )
        (ASSETS_DIR / f"benchmark-hachu-nps-{theme}.svg").write_text(
            render_nps_svg(theme, means), encoding="utf-8"
        )
    print("Generated 4 SVG files in", ASSETS_DIR)


if __name__ == "__main__":
    main()
