# Prebuilt binaries

English | [日本語](../ja/prebuilt-binaries.md)

Each engine release on the [GitHub Releases page](https://github.com/stepney141/minase/releases) carries prebuilt binaries for nine targets.
Pick the archive that matches your OS and CPU.

| OS | x86-64, baseline build | x86-64, AVX2 build | ARM64 (aarch64) |
|---|---|---|---|
| Windows 10 or later (on ARM64, tested on Windows 11) | `windows-x86_64-sse42` | `windows-x86_64-avx2` | `windows-aarch64` |
| macOS 11 or later | `macos-x86_64-sse42` (Intel) | `macos-x86_64-avx2` (Intel) | `macos-aarch64` (Apple Silicon) |
| Linux with glibc 2.28 or later | `linux-x86_64-sse42` | `linux-x86_64-avx2` | `linux-aarch64` |

## Choosing between `avx2` and `sse42`

On x86-64, choose `avx2` if your CPU supports the x86-64-v3 feature set (AVX2, BMI1, BMI2, and FMA); otherwise, or if you are unsure, choose `sse42`.
The `sse42` builds target the x86-64-v2 level (SSE4.2 and POPCNT).
In [our measurement](../../measurements/cross-platform-binary-release/x86-64-v2-v3-bench-speed.md) (Japanese), the `avx2` build was about 2% faster in search speed than the `sse42` build, so choosing `sse42` sacrifices little.

## Verification and extraction

After downloading an archive, verify its checksum against `SHA256SUMS.txt` from the same release and extract it.
Each archive includes `README-BINARY.txt`, which lists the exact CPU requirements and the minimal settings needed to run the engine.
The archives do not include an evaluation network, so download one separately as described in [Engine usage](engine-usage.md).

## First-launch OS warnings

Windows and macOS may display a warning on first launch.

- On Windows, when SmartScreen reports an unrecognized app, select "More info" and then "Run anyway".
- On macOS, run `xattr -d com.apple.quarantine ./minase` in the extracted directory, or allow the app under "Privacy & Security" in System Settings.

## Release test scope

Release testing for the prebuilt binaries covers only the default alpha-beta search with an NNUE network over USI and CECP.
The binaries also contain the AlphaZero-style search (which loads ONNX Runtime dynamically) and developer subcommands (for matches, tuning, and data generation), but those are not covered by the release tests.
