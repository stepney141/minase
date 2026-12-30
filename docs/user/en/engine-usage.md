# Engine usage

English | [日本語](../ja/engine-usage.md)

## Protocols and required options

Start Minase with `--protocol` to select the Universal Shogi Interface (USI) or the Chess Engine Communication Protocol (CECP).

```bash
./target/release/minase --protocol usi
./target/release/minase --protocol cecp
```

If you use a [prebuilt binary](prebuilt-binaries.md), replace `./target/release/minase` with the extracted `minase` or `minase.exe`.

With the default alpha-beta search, you must supply both a rule set (`RuleSet` or `RulesFile`) and a local evaluation network (`EvalFile`).
Download a compatible [published network](https://huggingface.co/stepney141/minase-nets), or consult the [network guide](../../guides/evaluation-nnue.md#探索の測定に使う標準のネット) (Japanese) for the network used in search benchmarks.
Replace `/path/to/network.nnue` in the examples below with the absolute path to the file.
Minase identifies the format from the file contents, so a converted `.bin` network also works.

### USI

In a USI session, send `usi`, wait for `usiok`, then set both options before `isready`.

```text
usi
setoption name RuleSet value JCSA
setoption name EvalFile value /path/to/network.nnue
isready
```

In response to `isready`, Minase prints the file's SHA-256 digest on the `info string network_sha256` line, then sends `readyok`.

### CECP (XBoard)

A CECP client sends `option RuleSet=JCSA` and `option EvalFile=/path/to/network.nnue` before `new`.
In XBoard, pass the network with `-firstOptions "EvalFile=/path/to/network.nnue"` and the rule set with `-firstInitString $'option RuleSet=JCSA\nnew\n'`.
Do not set `RuleSet` through `-firstOptions` or the Engine Settings dialog: XBoard 4.9.1 and WinBoard 4.9.1 can write string option values past the end of their buffer.
Connecting through the UCI2WB protocol adapter is not supported because it truncates lines at 254 bytes.

In both protocols, Minase reports an error and exits if either required setting is missing or the network cannot be loaded.

## Rule sets (`RuleSet` and `RulesFile`)

`RuleSet` accepts a preset (`JCSA`, `lishogi`, or `hachu`), a preset with `+`-separated changes, or a complete `+`-separated list of options; you can also load a rule set from a text file via `RulesFile`.
See [Rule sets](rule-sets.md) for the syntax, all four option groups, and the modifier flags.

## Byoyomi clocks

Once its main time is used up, the engine searches each move for up to the byoyomi time minus the USI option `ByoyomiMargin` (milliseconds, default 30).
The default suits a local GUI on an idle machine.
Raise it when playing over a network or when the machine is busy, especially with pondering; the lishogi bot uses 3000 (3 seconds).

```text
setoption name ByoyomiMargin value 3000
```

## Draw value

Under the repetition rule `repetition:fourfold-draw`, the search scores a repetition draw with the USI options `DrawValueBlack` and `DrawValueWhite` (centipawns, default 0, range -28999 to 28999).
The option for the side to move at the root is selected when a search starts, and the value applies unchanged to that side and negated to the opponent, as in YaneuraOu.
A negative value makes the engine prefer any move scored above it over a repetition draw; the lishogi bot uses -1 so that only ties are broken against the draw.
With the default of 0, repetition draws are scored as 0 (neither avoided nor sought).

```text
setoption name DrawValueBlack value -1
setoption name DrawValueWhite value -1
```
