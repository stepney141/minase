# Contributing to Minase

This guide explains how to report issues, build and test the workspace, and submit pull requests to Minase.
English is the default language for issues, pull requests, commit messages, and public API documentation, though Japanese is also welcome in issue and pull request discussions.

## Ways to contribute

Contributions generally fall into three categories.

- **Bug reports**: Open an issue with the Minase version or commit hash, the rule set in use, minimal reproduction steps, and any relevant protocol transcripts or position strings in Shogi Forsyth-Edwards Notation (SFEN).
- **Rules and protocol fixes**: Report or fix discrepancies against supported chu shogi rules, the Universal Shogi Interface (USI), or the Chess Engine Communication Protocol (CECP). The rule definitions and rule options supported by Minase are documented in [docs/rules/chu-shogi.md](docs/rules/chu-shogi.md) (Japanese).
- **Code improvements and features**: Submit pull requests for bug fixes, performance improvements, library enhancements, or engine features. For large architectural changes or modifications to search, evaluation, or time management, open an issue first to agree on the approach and testing requirements before starting major work.

## Repository layout and licensing

Different parts of this repository carry different licenses, so check which area your change touches before opening a pull request.

| Path | Contents | License |
|---|---|---|
| `crates/minase-core` | Rules library (boards, pieces, legal-move generation, rule sets, and notation) | MIT |
| `crates/minase` | Engine binary and library (search, evaluation, USI/CECP front ends, and bundled tools) | GPL-3.0-or-later |
| `crates/minase-trainer` | Internal training crate (`publish = false`) | Unlicensed (all rights reserved) |
| `apps/desktop` | Desktop application (a Tauri v2 back end in its own Cargo workspace, and a TypeScript front end) | GPL-3.0-or-later |
| `apps/wasm` | Browser application (WebAssembly engine and rules-query crates in their own Cargo workspace, and a TypeScript front end) | GPL-3.0-or-later |
| `packages/chushogi-ui` | Shared UI components used by both applications (`@stepney141/minase-chushogi-ui`), including the `ryoko_1kanji` piece images | GPL-3.0-or-later for code and CSS; CC BY-SA 4.0 for the piece images |
| `docs/`, `scripts/`, `tools/` | Internal design records, guides, automation scripts, and auxiliary tooling | Unlicensed (all rights reserved) |

The TypeScript front ends in `apps/desktop` and `apps/wasm`, together with `packages/chushogi-ui`, are npm workspaces declared in the root `package.json` and share the root `package-lock.json`.
They require Node.js 24 (see `.node-version`).
The Rust code for `apps/desktop` (under `apps/desktop/src-tauri`) and `apps/wasm` is excluded from the root Cargo workspace, so the commands in the next section do not build or test it.
The additional checks for `apps/` and `packages/chushogi-ui` are listed in [docs/guides/testing-operations.md](docs/guides/testing-operations.md) (Japanese).

External contributions are primarily expected under `crates/minase-core` and `crates/minase`.
Because `crates/minase-trainer`, `docs/`, `scripts/`, and `tools/` are unlicensed and maintained internally, open an issue to discuss any proposed changes under them before submitting a pull request.
Internal development documents under `docs/` are maintained primarily in Japanese; see [docs/README.md](docs/README.md) for their layout.

## Development setup and local checks

Building from source requires Rust 1.92 or later for `minase` and Rust 1.88 or later for `minase-core` (2024 edition).
Continuous integration (CI) runs [cargo-nextest](https://nexte.st/) to execute tests with per-test timeouts, although `cargo test` also works for quick local runs.

The workspace enforces several code quality rules in [Cargo.toml](Cargo.toml).
`unsafe` code is forbidden across the workspace (`unsafe_code = "forbid"`), missing documentation on public items produces warnings, and Clippy warnings are treated as errors in CI.
When suppressing a lint, use `#[expect(..., reason = "...")]` with an explicit explanation rather than `#[allow(...)]`.

Before opening a pull request, run the following checks locally.

```bash
cargo fmt --all --check
cargo clippy --workspace --all-targets -- -D warnings
cargo clippy --workspace --lib --bins -- -D warnings
cargo test --workspace
RUSTDOCFLAGS="-D warnings" cargo doc --no-deps -p minase-core
RUSTDOCFLAGS="-D warnings" cargo doc --no-deps -p minase
cargo test --workspace --doc
```

If you have `cargo-nextest` installed, prefer `cargo nextest run --workspace` over `cargo test --workspace`.
Run both Clippy commands because `--all-targets` compiles test targets with additional features enabled, whereas `--lib --bins` checks non-test code paths separately.
CI also checks non-default feature combinations (`search-stats`, `tuning`, and `embedded-pst-search`), `wasm32-unknown-unknown` builds, minimum supported Rust versions (MSRV), and wall-clock and sleep usage rules enforced by [scripts/ci/check_clock_exceptions.py](scripts/ci/check_clock_exceptions.py).
See [.github/workflows/ci.yml](.github/workflows/ci.yml) and [docs/guides/testing-operations.md](docs/guides/testing-operations.md) (Japanese) for the complete check matrix.
Testing scope and determinism rules are described in [docs/guides/testing-minase-rules.md](docs/guides/testing-minase-rules.md) (Japanese).

## Public API documentation

Documentation comments (`//!` and `///`) on public items in `minase-core` and `minase` that are not marked `#[doc(hidden)]` are published on docs.rs and must be written in English.
Keep public rustdoc self-contained for external library users, without referencing internal repository paths (such as `docs/adr/`) or internal development procedures.
Internal shared modules may remain marked `#[doc(hidden)]` with internal developer comments.

## Commit conventions and search-result checks

Commit messages must follow [Conventional Commits 1.0.0](https://www.conventionalcommits.org/en/v1.0.0/) with an imperative English subject line in the form `<type>(<scope>): <summary>`.
The `<scope>` is optional and names the affected module, such as `search`, `eval`, `movegen`, `usi`, or `match`.

| Type | When to use | May change search results |
|---|---|---|
| `feat` | User-visible features, and search, evaluation, or time-management changes that can affect playing strength | Yes |
| `fix` | Bug fixes | Yes |
| `perf` | Speed improvements that do not change search results | No |
| `refactor` | Structural changes that preserve behavior | No |
| `test` | Test-only changes | No |
| `docs` | Documentation changes, including `docs/`, `docs/rules/chu-shogi.md`, and measurement records | No |
| `build` | Dependency and build configuration changes | No |
| `ci` | Changes to `.github/workflows/` and `scripts/ci/` | No |
| `revert` | Reverting an earlier commit | Inherits from reverted commit |
| `chore` | Other maintenance tasks | No |

Speed improvements that alter the search tree must use `feat` rather than `perf` and go through playing-strength verification.

### Automated search-result invariance check

In addition to classifying changes, the commit type declares whether a commit is allowed to alter search results.
The `bench-unchanged` CI job runs [scripts/bench/check_bench_unchanged.py](scripts/bench/check_bench_unchanged.py) on every pull request and verifies that consecutive commits declared not to change search results produce identical outputs from the engine's USI `bench` command on fixed positions.

- Adding `!` after the commit type or scope for a breaking change does not alter the search-result declaration.
- Commits that change the `bench` output format, the benchmark position set, or the fixed test network change the comparison baseline and must use `feat`.
- When reverting an earlier commit, do not use Git's default `Revert "<subject>"` subject line. Use `revert: <summary>` or `revert(<scope>): <summary>`, and put a single line `This reverts commit <full-40-character-hash>.` in the commit body. A `revert` inherits the search-result declaration of the reverted commit, and reverting a merge commit is treated as allowed to change search results.
- If a non-merge commit declared not to change search results (`perf`, `refactor`, `test`, `docs`, `build`, `ci`, or `chore`) did in fact change search results and is already part of shared history, do not rewrite its subject. Instead, add a `Changes-search-results: <full-40-character-hash>` line referencing that ancestor commit in the body of a later commit.
- Non-merge commits whose subject, `revert` target line, or `Changes-search-results:` line violates these rules fail the CI check.

### Breaking changes

Backward compatibility applies to USI options, engine startup arguments (`--protocol`, `--search`, and `--io-log`), rule options, and the public Rust API of `minase-core` and `minase`.
Mark any commit that breaks compatibility in those interfaces by appending `!` immediately after the type or scope and adding a `BREAKING CHANGE:` footer to the commit body.
Developer subcommands of the `minase` binary (such as `minase match run`) and their flags are not covered by compatibility guarantees.

## Search, evaluation, and strength testing

Changes to search, evaluation, or time management that can affect playing strength are accepted or rejected based on Sequential Probability Ratio Testing (SPRT) self-play matches.
SPRT matches must compare one commit directly against another without adding toggle flags to the engine or match harness to switch between old and new behavior.

Standard match commands, statistical criteria, and recording formats are documented in [docs/guides/sprt.md](docs/guides/sprt.md) and [docs/guides/sprt-reference.md](docs/guides/sprt-reference.md) (both in Japanese).
If you do not have the compute resources to run a full SPRT locally, open an issue or a draft pull request describing the change and any local `bench` or diagnostic results so we can discuss verification.

## Submitting a pull request

Fork the repository, create a branch from `master`, and open a pull request against `master`.
Before marking a pull request ready for review, confirm the following items.

- Local formatting, Clippy, test, rustdoc, and doctest checks pass.
- Every non-merge commit follows the Conventional Commits and search-result declaration rules above.
- If you edited Markdown files, internal links pass `python3 scripts/ci/check_doc_links.py`.
- The pull request description explains the problem being solved, summarizes the verification performed, and links any related issue.
