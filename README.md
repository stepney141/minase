# Minase

[![CI](https://github.com/stepney141/minase/actions/workflows/ci.yml/badge.svg?branch=master)](https://github.com/stepney141/minase/actions/workflows/ci.yml)
[![crates.io: minase](https://img.shields.io/crates/v/minase?label=minase)](https://crates.io/crates/minase)
[![crates.io: minase-core](https://img.shields.io/crates/v/minase-core?label=minase-core)](https://crates.io/crates/minase-core)

Minase is a legal-move generation library and playing engine for chu shogi, written in Rust.
It supports the rules of the [Japan Chu Shogi Association](https://www.chushogi-renmei.com/), the online playing site lishogi, and engines such as [HaChu](https://salsa.debian.org/debian/hachu).
The supported rules and their sources are documented in [chu-shogi.md](docs/rules/chu-shogi.md) (Japanese).

## Name

Minase is pronounced "mee-nah-seh" with three syllables, and the final "e" is sounded.
The name comes from Minase Kanenari (水無瀬兼成, 1514–1602), a court noble known as a calligrapher who made shogi pieces, including sets for chu shogi.
The Minase family still keeps a chu shogi set inscribed with his age, 86, and Shimamoto Town in Osaka designated the family's Minase pieces, including this set, as a cultural property in 2009.
These facts are documented in Japanese by the [Japanese Wikipedia article on Kanenari](https://ja.wikipedia.org/wiki/%E6%B0%B4%E7%84%A1%E7%80%AC%E5%85%BC%E6%88%90) and a [Shimamoto Town cultural property bulletin](https://www.town.shimamoto.lg.jp/uploaded/attachment/3733.pdf).

## Overview

- Rules: The implementation covers the lion's two-step move (igui and jitto), the sente-lion restriction, protection of the lion (including indirect protection through a discovered attack), promotion rights, repetition, and bare-king endings. Local rules are selected with rule codes (groups L, P, R, and E) or with the presets `JCSA` and `lishogi`.
- Protocols: The engine speaks USI (including the lishogi extensions) and CECP (XBoard).
- Search and evaluation: The search uses alpha-beta, quiescence search, iterative deepening, a transposition table, and Lazy SMP for parallel search. The evaluation uses an NNUE (efficiently updatable neural network) loaded from an external network file.
- Verification: The repository includes unit tests, perft, replay checks against real game records, and an SPRT self-play harness.
- `unsafe` code is forbidden in both crates through the workspace lint settings in Cargo.toml.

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

Search speed in nodes per second (NPS) was measured on 15 canonical positions (the `bench` test set described in "Bundled tools" below, normalized to Black (sente) to move) with a 256 MB transposition table. On 1 thread, Minase evaluates an NNUE per node and runs at about 70% of HaChu's handcrafted-evaluation speed. Because Minase supports Lazy SMP while HaChu is single-threaded, throughput scales to 12.27M NPS (13.49x) on 16 threads.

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
- Node-count definitions: Minase counts moves applied to the board during search (matching Stockfish and YaneuraOu), which agrees closely with HaChu's search-entry counter; see [node-count-definition-2026-09-19.md](docs/audits/node-count-definition-2026-09-19.md) (Japanese).
- Full record and scripts: [hachu-v320-benchmark.md](docs/measurements/adhoc/hachu-v320-benchmark.md) (Japanese).

</details>

## Repository layout

The repository is a Cargo workspace with two crates.

| Crate | Directory | Contents |
|---|---|---|
| `minase-core` | [crates/minase-core](crates/minase-core) | The rules library: board, pieces, positions, legal-move generation, rule sets, game adjudication, and SFEN/USI/CECP notation |
| `minase` | [crates/minase](crates/minase) | The engine: search, evaluation, the USI and CECP front ends, and the development tools listed below |

Development documents, including the rule book, live in [docs/](docs/) and are written in Japanese.

## Prebuilt binaries

Each engine release on the [GitHub Releases page](https://github.com/stepney141/minase/releases) carries prebuilt binaries for nine targets, so you can run Minase without a Rust toolchain.
Pick the archive that matches your OS and CPU.
Most Windows and Linux PCs use x86-64, which is also called x64 or amd64.

| OS | x86-64, baseline build | x86-64, AVX2 build | ARM64 (aarch64) |
|---|---|---|---|
| Windows 10 or later (on ARM64, tested on Windows 11) | `windows-x86_64-sse42` | `windows-x86_64-avx2` | `windows-aarch64` |
| macOS 11 or later | `macos-x86_64-sse42` (Intel) | `macos-x86_64-avx2` (Intel) | `macos-aarch64` (Apple Silicon) |
| Linux with glibc 2.28 or later | `linux-x86_64-sse42` | `linux-x86_64-avx2` | `linux-aarch64` |

On x86-64, choose `avx2` if your CPU supports the x86-64-v3 feature set (AVX2, BMI1, BMI2, and FMA); otherwise, or if you are unsure, choose `sse42`.
The `sse42` builds target the x86-64-v2 level (SSE4.2 and POPCNT).
In [our measurement](docs/measurements/cross-platform-binary-release/x86-64-v2-v3-bench-speed.md) (Japanese), the `avx2` build was about 2% faster in search speed than the `sse42` build, so choosing `sse42` sacrifices little.

After downloading an archive, verify its checksum against `SHA256SUMS.txt` from the same release and extract it.
Each archive includes `README-BINARY.txt`, which lists the exact CPU requirements and the minimal settings needed to run the engine.
The archives do not include an evaluation network, so download one separately as described in [Running the engine](#running-the-engine).

Because the binaries are not signed with a developer certificate or notarized, Windows and macOS display a warning on first launch.

- On Windows, when SmartScreen reports an unrecognized app, select "More info" and then "Run anyway".
- On macOS, run `xattr -d com.apple.quarantine ./minase` in the extracted directory, or allow the app under "Privacy & Security" in System Settings.

Release testing for the prebuilt binaries covers only the default alpha-beta search with an NNUE network over USI and CECP.
The binaries also contain the AlphaZero-style search (which loads ONNX Runtime at runtime) and the subcommands listed in [Bundled tools](#bundled-tools), but those are not covered by the release tests.

## Requirements

A Rust toolchain is required only when building from source: Rust 1.92 or later for the `minase` engine, and Rust 1.88 or later for the `minase-core` library (2024 edition).

## Build

```bash
git clone https://github.com/stepney141/minase.git
cd minase
cargo build --release
```

The engine binary is written to `target/release/minase`.

## Usage

### Running the engine

Start Minase with `--protocol` to select the Universal Shogi Interface (USI) or the Chess Engine Communication Protocol (CECP).

```bash
./target/release/minase --protocol usi
./target/release/minase --protocol cecp
```

With the default alpha-beta search, you must supply both a rule set (`RuleSet`) and a local evaluation network (`EvalFile`).
Download a compatible [published network](https://huggingface.co/stepney141/minase-nets) or consult the [network guide](docs/guides/evaluation-nnue.md#探索の測定に使う標準のネット) (Japanese) for the network used in search benchmarks.
Replace `/path/to/network.nnue` in the examples with the absolute path to the file. Minase identifies the format from the file contents, so a converted `.bin` network also works.

In a USI session, send `usi`, wait for `usiok`, then set both options before `isready`.

```text
usi
setoption name RuleSet value JCSA
setoption name EvalFile value /path/to/network.nnue
isready
```

In response to `isready`, Minase prints the file's SHA-256 digest on the `info string network_sha256` line, then sends `readyok`.

A CECP client sends `option RuleSet=JCSA` and `option EvalFile=/path/to/network.nnue` before `new`.
In XBoard, pass the network with `-firstOptions "EvalFile=/path/to/network.nnue"` and the rule set with `-firstInitString $'option RuleSet=JCSA\nnew\n'`.
Do not set `RuleSet` through `-firstOptions` or the Engine Settings dialog: XBoard 4.9.1 and WinBoard 4.9.1 can write string option values past the end of their buffer.
Connecting through the UCI2WB protocol adapter is not supported because it truncates lines at 254 bytes.

In both protocols, Minase reports an error and exits if either setting is missing or the network cannot be loaded.

`RuleSet` accepts a preset, a preset with `+`-separated changes, or a complete `+`-separated list of rule options. Preset and option names are ASCII case-insensitive.

- `JCSA`: the rules of the Japan Chu Shogi Association, with its repetition rule replaced by fourfold-repetition adjudication (`repetition:fourfold-draw`).
- `lishogi`: the rules used on lishogi.
- `hachu`: HaChu's default settings.

Every rule set selects one option from each of four groups (`lion-counter:`, `promotion:`, `repetition:`, and `exhaustion:`) and may add modifier flags.
To change part of a preset, start with its name and append only the changes, separated by `+`.
An option from one of the four groups replaces the preset's choice in that group, a modifier flag enables that modifier, and a modifier flag prefixed with `no-` removes it.
For example, `lishogi+exhaustion:none` is lishogi without the bare-king adjudication, and `lishogi+no-kirin-promotion-recapture` drops one modifier.
A change that leaves the preset unchanged is rejected (for example, `lishogi+royal-capture-only`, because `lishogi` already enables that modifier).

A complete list has no preset and must contain exactly one option from each of the four groups. It may also include modifier flags. For example, `lion-counter:protected+promotion:standard+repetition:fourfold-draw+exhaustion:standard` is equivalent to `JCSA`. See Article 33 of the [rulebook](docs/rules/chu-shogi.md) (Japanese) for the full list of options and modifier flags.

You can also write a rule set in a text file with one item (a preset, option, or modifier) per line instead of joining them with `+`, using `#` to start a comment.
Pass its path with `setoption name RulesFile value /path/to/rules.txt` in USI or `option RulesFile=/path/to/rules.txt` in CECP instead of setting `RuleSet`.

```text
# lishogi without the bare-king adjudication
lishogi
exhaustion:none
```

### Byoyomi clocks

Once its main time is used up, the engine searches each move until the byoyomi minus the USI option `ByoyomiMargin` (milliseconds, default 30).
The default suits a local GUI on an idle machine.
Raise it when the move travels over a network or the machine is busy, especially with pondering; the lishogi bot uses 3000.

```text
setoption name ByoyomiMargin value 3000
```

### Draw value

Under the repetition rule `repetition:fourfold-draw`, the search scores a repetition draw with the USI options `DrawValueBlack` and `DrawValueWhite` (centipawns, default 0, range -28999 to 28999).
The option for the side to move at the root is selected when a search starts, and the value applies with a positive sign to that side and a negative sign to the opponent, as in YaneuraOu.
A negative value makes the engine prefer any move scored above it over a repetition draw; the lishogi bot uses -1 so that only ties are broken against the draw.
The default leaves the search unchanged.

```text
setoption name DrawValueBlack value -1
setoption name DrawValueWhite value -1
```

## Using Minase as a library

Add `minase-core` to Cargo.toml to use position handling and legal-move generation from Rust. The library does not depend on the engine.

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

## Bundled tools

The crate builds a single executable, `minase`.
Started with `--protocol`, it runs the engine; the measurement and data tools run as its subcommands.

| Command | Purpose |
|---|---|
| `minase --protocol <usi\|cecp>` | The engine |
| `minase match run` | SPRT harness for self-play and matches against external engines |
| `minase match report` | Recomputes Elo and statistics from saved match records |
| `minase spsa` | Tunes search and time-management parameters with SPSA |
| `minase data selfplay` | Generates self-play data for evaluation training |
| `minase data lishogi` | Converts lishogi game records into training data |
| `minase dev usi-random` | Random-move engine for calibrating the harness |

Diagnostics of the engine itself are USI commands of the running engine, not subcommands.

| USI command | Purpose |
|---|---|
| `bench [depth <N>] [threads <N>] [repetitions <N>]` | Benchmarks the search on fixed positions |
| `perft <depth> [divide]` | Counts legal-move paths from the current position |
| `random-play [games <N>] [seed <S>] ...` | Checks invariants with random play under the session's rules |
| `nn-eval out <path>`, `nn-fixture out <path>` | Write the network's outputs on fixed positions, and the fixed positions themselves |
| `d`, `eval`, `tt` | Show the position, the evaluation, and transposition-table entries |

This example runs a depth-5 benchmark with the same network used for play.

```bash
net=/path/to/network.nnue
printf 'usi\nsetoption name RuleSet value JCSA\nsetoption name EvalFile value %s\nisready\nbench depth 5\nquit\n' "$net" \
  | ./target/release/minase --protocol usi
```

After `readyok`, Minase prefixes each benchmark line with `info string`.
The line `info string end` indicates that the benchmark completed successfully.
The commands are described in [docs/guides/usi-commands.md](docs/guides/usi-commands.md) and [docs/guides/usi-extensions.md](docs/guides/usi-extensions.md) (Japanese).

## License

`crates/minase-core` is licensed under the [MIT License](crates/minase-core/LICENSE-MIT), and `crates/minase` is licensed under the [GNU General Public License, version 3 or later](crates/minase/COPYING). The engine binaries link the library, and their combination is distributed under GPL-3.0-or-later. The evaluation networks published at [stepney141/minase-nets](https://huggingface.co/stepney141/minase-nets) on Hugging Face Hub are licensed under the [Creative Commons Attribution 4.0 International License (CC BY 4.0)](https://creativecommons.org/licenses/by/4.0/). All other files in this repository, including `docs/` and `scripts/`, are not licensed, and the copyright holder reserves all rights to them.
