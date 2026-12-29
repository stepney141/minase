# minase

`minase` is a chu shogi engine that speaks USI (including the lishogi extensions) and CECP (XBoard).
It searches with alpha-beta, quiescence search, iterative deepening, a transposition table, and Lazy SMP, and evaluates positions with an NNUE network (a small neural network that is updated incrementally move by move) read from an external file.
The rules come from the [`minase-core`](https://crates.io/crates/minase-core) library.

## Running the engine

`--protocol` is required and selects USI or CECP.

```bash
minase --protocol usi
minase --protocol cecp
```

The rule set is given after startup, and the engine has no default rule set.
A USI client sets the option `RuleSet` before `isready` (`setoption name RuleSet value JCSA`), and a CECP client sends `option RuleSet=JCSA` before `new`.
If `isready` or `new` arrives before a rule set, the engine reports the error and exits with status 1.

The engine also has no built-in network.
Download the network file attached to the GitHub release of the same version, check its SHA-256 against the one in the release notes, and give its path with the option `EvalFile`.
A USI client sets `EvalFile` before `isready` (`setoption name EvalFile value /path/to/network.bin`), and a CECP client sends `option EvalFile=/path/to/network.bin` before `new`.
The engine reads the file at `isready` (in CECP, at `new` or when a search starts) and reports `info string network_sha256 <64 hex digits>` just before `readyok`.
If `EvalFile` is not set, or the file cannot be read or is not a valid network, the engine reports the error and exits with status 1.
A relative path is resolved from the working directory of the engine.

`RuleSet` accepts the presets `JCSA` (the rules of the Japan Chu Shogi Association with its repetition rule replaced by fourfold-repetition adjudication), `lishogi` (the rules used on lishogi), and `hachu` (HaChu's default settings), or a `+`-separated list with one option from each of `lion-counter`, `promotion`, `repetition`, and `exhaustion`, plus optional modifier flags (for example, `lion-counter:protected+promotion:standard+repetition:fourfold-draw+exhaustion:standard`). Preset and option names are ASCII case-insensitive, and the value must not contain spaces.
A preset may be followed by `+`-separated changes: an option that replaces the preset's choice in its group, a modifier flag to add, or `no-` prefixed to a modifier flag to remove it (for example, `lishogi+exhaustion:none` or `lishogi+no-kirin-promotion-recapture`). A change that leaves the preset unchanged is rejected.
Instead of `RuleSet`, `RulesFile` takes the path of a text file containing one preset, option, or modifier per line without `+`, where `#` starts a comment (`setoption name RulesFile value /path/to/rules.txt` in USI, `option RulesFile=/path/to/rules.txt` in CECP). Whichever of `RuleSet` and `RulesFile` arrives later sets the rules for the next game.
The rule options are defined in [chu-shogi.md](https://github.com/stepney141/minase/blob/master/docs/rules/chu-shogi.md) (Japanese).

`cargo install minase` installs the single executable `minase`. The development tools used in the [Minase repository](https://github.com/stepney141/minase), such as the SPRT harness (`minase match run`) and the parameter tuner (`minase spsa`), run as its subcommands. Diagnostics of the engine itself, such as `bench` and `perft`, are USI commands of the running engine.

## Using minase as a library

Set `default-features = false` in the dependency declaration to omit host-dependent dependencies and build the library for `wasm32-unknown-unknown`. Alpha-beta search and the local USI session are available in this build.

- `native` (enabled by default) includes the executable, CECP, PV-MCTS, and the host-dependent match and development tools.
- `embedded-pst-search` (disabled by default) lets the browser-oriented local USI session explicitly select the embedded PST+FM evaluation. It does not change the executable's `EvalFile` requirement.
- `search-stats` (disabled by default) enables per-worker search statistics reported by the USI `bench` command and exposed as `search::SearchStats`.

## License

GPL-3.0-or-later. See [COPYING](COPYING).
The engine binaries include the MIT-licensed `minase-core`, and the combination is distributed under GPL-3.0-or-later.
