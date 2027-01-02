# Minase

[![CI](https://github.com/stepney141/minase/actions/workflows/ci.yml/badge.svg?branch=master)](https://github.com/stepney141/minase/actions/workflows/ci.yml)
[![crates.io: minase](https://img.shields.io/crates/v/minase?label=minase)](https://crates.io/crates/minase)
[![crates.io: minase-core](https://img.shields.io/crates/v/minase-core?label=minase-core)](https://crates.io/crates/minase-core)

English | [日本語](README.ja.md)

Minase is a legal-move generation library and playing engine for chu shogi, written in Rust.
It supports the rules of the [Japan Chu Shogi Association](https://www.chushogi-renmei.com/), the online playing site lishogi, and engines such as [HaChu](https://salsa.debian.org/debian/hachu).
The supported rules and their sources are documented in [chu-shogi.md](docs/rules/chu-shogi.md) (Japanese).

## Name

Minase is pronounced "mee-nah-seh" with three syllables, and the final "e" is sounded.
The name comes from Minase Kanenari (水無瀬兼成, 1514–1602), a court noble known as a calligrapher who made shogi pieces, including sets for chu shogi.
The Minase family still keeps a chu shogi set inscribed with his age, 86, and Shimamoto Town in Osaka designated the family's Minase pieces, including this set, as a cultural property in 2009.
These facts are documented in Japanese by the [Japanese Wikipedia article on Kanenari](https://ja.wikipedia.org/wiki/%E6%B0%B4%E7%84%A1%E7%80%AC%E5%85%BC%E6%88%90) and a [Shimamoto Town cultural property bulletin](https://www.town.shimamoto.lg.jp/uploaded/attachment/3733.pdf).

## Overview

- Rules: The implementation covers the lion's two-step move (igui and jitto), the sente-lion restriction, protection of the lion (including indirect protection through a discovered attack), promotion rights, repetition, and bare-king endings. Local rules are selected with rule options (the `lion-counter:`, `promotion:`, `repetition:`, and `exhaustion:` groups plus modifier flags) or with the presets `JCSA`, `lishogi`, and `hachu`.
- Protocols: The engine speaks USI (including the lishogi extensions) and CECP (XBoard).
- Search and evaluation: The search uses alpha-beta, quiescence search, iterative deepening, a transposition table, and Lazy SMP for parallel search. The evaluation uses an NNUE (efficiently updatable neural network) loaded from an external network file.
- Verification: The repository includes unit tests, perft, and a Sequential Probability Ratio Test (SPRT) self-play harness.
- `unsafe` code is forbidden in both the library crate (`minase-core`) and the engine crate (`minase`).

## Benchmarks

Minase v3.2.0 with its standard NNUE network (published at [stepney141/minase-nets](https://huggingface.co/stepney141/minase-nets)) was benchmarked against [HaChu](https://salsa.debian.org/debian/hachu) 0.21 on the same machine under HaChu's default rule set (Minase's `hachu` preset).

### Strength under time odds

At equal time (60 s + 1 s per move, 1 thread), Minase won all 200 games against HaChu. To measure the strength gap beyond saturation, HaChu was held at 60 s + 1 s while Minase's clock was reduced to 1/16, 1/32, and 1/64 across 100 paired openings (200 games) per condition. Even at 1/64 time (0.937 s + 0.016 s), Minase won significantly more games than it lost. Intervals in the table below are 95% confidence intervals (CI).

<picture>
  <source media="(prefers-color-scheme: dark)" srcset="docs/assets/benchmark-hachu-strength-dark.svg">
  <source media="(prefers-color-scheme: light)" srcset="docs/assets/benchmark-hachu-strength-light.svg">
  <img alt="Strength of minase v3.2.0 against HaChu 0.21 under time odds" src="docs/assets/benchmark-hachu-strength-light.svg" width="760">
</picture>

| Time odds | Minase clock | W-D-L (200 games) | Win rate (95% CI) | Estimated Elo (95% CI) |
|---|---|---:|---:|---|
| 1/1 (equal) | 60 s + 1 s | 200-0-0 | 100.0% | +inf |
| 1/16 | 3.75 s + 0.062 s | 197-0-3 | 98.5% (96.8% to 100.0%) | +726.9 (+593.9 to +inf) |
| 1/32 | 1.875 s + 0.031 s | 182-0-18 | 91.0% (86.9% to 95.1%) | +401.9 (+330.0 to +511.9) |
| 1/64 | 0.937 s + 0.016 s | 116-0-84 | 58.0% (51.5% to 64.5%) | +56.1 (+10.7 to +103.4) |

### Search speed (nodes per second)

Search speed in nodes per second (NPS) was measured with a 256 MB transposition table. On 1 thread, Minase evaluates an NNUE per node and runs at about 70% of HaChu's handcrafted-evaluation speed. While HaChu is single-threaded, Minase supports Lazy SMP and scales to 12.27M NPS (13.49x) on 16 threads.

<picture>
  <source media="(prefers-color-scheme: dark)" srcset="docs/assets/benchmark-hachu-nps-dark.svg">
  <source media="(prefers-color-scheme: light)" srcset="docs/assets/benchmark-hachu-nps-light.svg">
  <img alt="Search speed comparison in nodes per second between HaChu 0.21 and minase v3.2.0" src="docs/assets/benchmark-hachu-nps-light.svg" width="760">
</picture>

| Engine | Threads | Evaluation | Mean NPS (2 runs) | Scaling (vs. Minase 1T) |
|---|---:|---|---:|---:|
| HaChu 0.21 | 1 | Handcrafted | 1,312,950 | 1.44x |
| Minase v3.2.0 | 1 | NNUE | 909,638 | 1.00x |
| Minase v3.2.0 | 4 | NNUE | 3,464,721 | 3.81x |
| Minase v3.2.0 | 8 | NNUE | 6,895,222 | 7.58x |
| Minase v3.2.0 | 16 | NNUE | 12,266,693 | 13.49x |

<details>
<summary>Measurement conditions</summary>

- Hardware and OS: Intel Core Ultra 7 265KF (20 physical cores, 20 logical cores), Linux, measured on 2026-12-08.
- Minase: v3.2.0 (commit `0a45cadc7b82d733400e6a656753440018515bac`) with `nnue/a/minase-nnue-sfnn_a_256x16x32_psqt-lishogi-20261124-41502087.nnue` (SHA-256 `415020879b9086772acb168397dfa406a1432350c151f87b635b3f271153d1a9`).
- HaChu: Debian package version `0.21-29-gdf26f4a-4` (upstream commit `df26f4a`), built with `gcc -O2`, connected via CECP with default rule options.
- Rules and transposition table: HaChu's default rule set (the `hachu` preset), with a 256 MB transposition table for each engine.
- Match protocol: 100 paired openings (200 games) per time-odds condition, running 16 games in parallel with 1 thread per engine and a maximum game length of 4096 plies (half-moves). Minase had 0 illegal moves, crashes, timeouts, or time forfeits in all 800 games; HaChu had 3 illegal moves in the 1/64 condition (re-scoring all 3 as HaChu wins still leaves Minase at 113-0-87, 56.5%).

</details>

## Repository layout

The root Cargo workspace contains two crates, and [apps/desktop](apps/desktop) houses the standalone Tauri v2 desktop application in its own Cargo workspace (`apps/desktop/src-tauri`) with a TypeScript front end.
[apps/wasm](apps/wasm) houses the browser application, which runs the engine as WebAssembly, and [packages/chushogi-ui](packages/chushogi-ui) holds the UI components that both applications share.

| Component | Directory | Contents |
|---|---|---|
| `minase-core` | [crates/minase-core](crates/minase-core) | The rules library: board, pieces, positions, legal-move generation, rule sets, game adjudication, and SFEN/USI/CECP notation |
| `minase` | [crates/minase](crates/minase) | The engine: search, evaluation, the USI and CECP front ends, and developer subcommands |
| `minase-desktop` | [apps/desktop](apps/desktop) | The Minase desktop application: Tauri v2 back end, bundled engine management, canonical JSON game records, and a unified interface for play, analysis, mate search, and position editing |
| `minase-wasm` | [apps/wasm](apps/wasm) | The browser application published at <https://stepney141.net/minase/wasm/>: WebAssembly builds of the engine and a rules-query module, plus a front end for playing against the engine and analyzing games |
| `@stepney141/minase-chushogi-ui` | [packages/chushogi-ui](packages/chushogi-ui) | Shared UI components: board, game record, evaluation graph, search information, rule settings, style sheet, and piece images |

User guides live in [docs/user/en/](docs/user/en/README.md) (Japanese in [docs/user/ja/](docs/user/ja/README.md)), and Japanese development documents, including the rulebook, live in [docs/](docs/).

## Prebuilt binaries

Each desktop application release (`desktop-vX.Y.Z`) on the [GitHub Releases page](https://github.com/stepney141/minase/releases) provides six `.zip` packages for x86_64 and ARM64 across Windows, macOS, and Linux, bundling the `minase` engine and the standard NNUE evaluation network for play, analysis, mate search, and position editing without extra setup.
See [Desktop application](docs/user/en/desktop-app.md) for system requirements, checksum verification, first-launch instructions for each OS, and saved file locations.

Each command-line engine release (`vX.Y.Z`) on the [GitHub Releases page](https://github.com/stepney141/minase/releases) carries prebuilt engine binaries for nine targets across Windows, macOS, and Linux.
See [Prebuilt binaries](docs/user/en/prebuilt-binaries.md) for the target list, choosing between `avx2` and `sse42`, checksum verification, first-launch OS warnings, and release test scope.

## Build

Both crates use the Rust 2024 edition: Rust 1.92 or later is required for the `minase` engine, and Rust 1.88 or later for the `minase-core` library.

```bash
git clone https://github.com/stepney141/minase.git
cd minase
cargo build --release
```

The engine binary is written to `target/release/minase`.

## Usage

Start Minase with `--protocol usi` (or `--protocol cecp`), and set both a rule set (`RuleSet`) and a local evaluation network (`EvalFile`) downloaded from [stepney141/minase-nets](https://huggingface.co/stepney141/minase-nets) (in USI, send both before `isready`).

```bash
./target/release/minase --protocol usi
```

```text
usi
setoption name RuleSet value JCSA
setoption name EvalFile value /path/to/network.nnue
isready
```

For running a prebuilt binary, CECP (XBoard) setup, byoyomi margins, and draw values, see [Engine usage](docs/user/en/engine-usage.md).
For presets, `RuleSet` and `RulesFile` syntax, and the full list of rule options and modifiers, see [Rule sets](docs/user/en/rule-sets.md).

## Using Minase as a library

Add `minase-core` to `Cargo.toml` to use position handling and legal-move generation from Rust. The library does not depend on the engine.

```rust
use minase_core::{Game, MoveGenerator, Position, Rules};

fn main() -> Result<(), Box<dyn std::error::Error>> {
    // Initial position
    let pos = Position::initial();

    // Legal-move generation
    let movegen = MoveGenerator::standard();
    let mut legal_moves = Vec::new();
    movegen.generate_moves(&pos, &mut legal_moves);
    println!("Legal moves in the initial position: {}", legal_moves.len());

    // Playing a game and adjudicating the result
    let mut game = Game::new(Rules::JCSA);
    if let Some(&mv) = legal_moves.first() {
        let status = game.play(mv)?;
        println!("Game status after the move: {status:?}");
    }

    Ok(())
}
```

## License

`crates/minase-core` is licensed under the [MIT License](crates/minase-core/LICENSE-MIT), while `crates/minase`, `apps/desktop`, `apps/wasm`, and the code and style sheet in `packages/chushogi-ui` are licensed under the [GNU General Public License, version 3 or later (GPL-3.0-or-later)](crates/minase/COPYING). The engine and desktop binaries and the browser WebAssembly builds link `minase-core`, so the combined artifacts are distributed under GPL-3.0-or-later.

The evaluation networks published at [stepney141/minase-nets](https://huggingface.co/stepney141/minase-nets) on Hugging Face Hub, including the standard network bundled with desktop releases, are licensed under the [Creative Commons Attribution 4.0 International License (CC BY 4.0)](https://creativecommons.org/licenses/by/4.0/). The `ryoko_1kanji` Scalable Vector Graphics (SVG) piece images in `packages/chushogi-ui/pieces/`, which are included in the desktop releases and the browser application, are licensed under the [Creative Commons Attribution-ShareAlike 4.0 International License (CC BY-SA 4.0)](https://creativecommons.org/licenses/by-sa/4.0/). All other files in this repository, including `docs/` and `scripts/`, are not licensed, and the copyright holder reserves all rights to them.
