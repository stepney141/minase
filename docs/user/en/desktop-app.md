# Desktop application

English | [日本語](../ja/desktop-app.md)

The Minase desktop application (executable `minase-desktop`) is a standalone chu shogi application for playing, analyzing, solving mate problems, and editing positions on a 12x12 board.
Each release archive bundles the `minase` engine together with the standard efficiently updatable neural network (NNUE) evaluation file `minase-nnue-direct_a_128-lishogi-20261215-546d2085.nnue`, so extracting the archive is enough to start without downloading extra files or writing configuration.
Out of the box, the default settings configure the Universal Shogi Interface (USI) transposition table `USI_Hash` to `256` MiB and set `Threads` to half the logical CPU cores, clamped to the range `1` through `4`.

## Release archives and system requirements

Desktop releases are published on the [GitHub Releases page](https://github.com/stepney141/minase/releases) under tags starting with `desktop-v` (for example, `desktop-v0.1.0`), separate from command-line engine tags (`v3.x.y`).
Pick the `.zip` archive that matches your operating system and CPU architecture; for standalone command-line engine archives, see [Prebuilt binaries](prebuilt-binaries.md).

| Operating system and requirements | 64-bit x86 (x86_64) | ARM64 (aarch64) |
|---|---|---|
| Windows 10 or later (Microsoft Edge WebView2 Runtime required) | `minase-desktop-vX.Y.Z-windows-x86_64.zip` | `minase-desktop-vX.Y.Z-windows-aarch64.zip` |
| macOS 11 or later (WebKit equivalent to Safari 16.4 or later) | `minase-desktop-vX.Y.Z-macos-x86_64.zip` (Intel) | `minase-desktop-vX.Y.Z-macos-aarch64.zip` (Apple Silicon) |
| Linux (Ubuntu 24.04 or equivalent: glibc 2.39 or later, WebKitGTK 4.1, GStreamer audio plugins) | `minase-desktop-vX.Y.Z-linux-x86_64.zip` | `minase-desktop-vX.Y.Z-linux-aarch64.zip` |

Every `x86_64` archive on Windows, macOS, and Linux bundles both the baseline SSE4.2 engine `minase-v2` and the AVX2 engine `minase-v3`.
At startup, the desktop application checks whether the CPU supports the full `x86-64-v3` instruction set (including AVX2, BMI1, BMI2, and FMA) and whether the operating system saves AVX state via `OSXSAVE` and `XCR0`.
When both checks pass, it launches `minase-v3` automatically; otherwise, it launches `minase-v2`.

## Checksum verification and first launch

Before launching, verify the downloaded `.zip` archive against `SHA256SUMS.txt` from the same `desktop-vX.Y.Z` release.
Use `sha256sum -c SHA256SUMS.txt --ignore-missing` on Linux, `shasum -a 256 -c SHA256SUMS.txt --ignore-missing` on macOS, or compare the output of `Get-FileHash .\minase-desktop-vX.Y.Z-windows-x86_64.zip -Algorithm SHA256` with `SHA256SUMS.txt` in Windows PowerShell.
Once verified, extract the `.zip` archive completely before following the steps for your operating system below.

### Windows

Extract the `.zip` archive into a local folder and launch `minase-desktop.exe`.
If Windows SmartScreen displays a "Windows protected your PC" prompt on first launch, select "More info" and then select "Run anyway".
The interface renders through the Microsoft Edge WebView2 Runtime.
If that runtime is missing on the machine, `minase-desktop.exe` displays an installation prompt before creating the main window and exits cleanly.

### macOS

Extracting the outer `.zip` archive produces the disk image `Minase-X.Y.Z-macos-aarch64.dmg` (or `Minase-X.Y.Z-macos-x86_64.dmg`) alongside the license files.
Open the `.dmg` file and copy `Minase.app` to `/Applications` or another directory path that does not traverse symbolic links before launching it.
The bundle carries only an ad-hoc signature.
If macOS Gatekeeper blocks the first launch, allow `Minase.app` under "Privacy & Security" in System Settings via "Open Anyway", or clear the quarantine extended attribute in Terminal:

```bash
xattr -cr /Applications/Minase.app
```

### Linux

Extract the `.zip` archive with `unzip`, which preserves the `0755` executable permissions on `bin/minase-desktop` and the bundled engine binaries, and run `bin/minase-desktop` directly.
On Ubuntu 24.04, install the WebKitGTK and GStreamer runtime packages if they are not already present:

```bash
sudo apt-get install libwebkit2gtk-4.1-0 libgtk-3-0t64 libayatana-appindicator3-1 librsvg2-2 gstreamer1.0-plugins-base gstreamer1.0-plugins-good
```

## Workspace modes and controls

All workspace modes share the same active game tree and board position inside a single window.
Switching away from an active game in progress or changing the interface language during a game prompts for confirmation before aborting the match and stopping engine search.

- **Human vs AI**: Choose Black or White, configure fixed time per move or main time plus byoyomi (1 s or longer in v0.1), toggle pondering, set MultiPV for the number of candidate lines, and select a rule set. Rule selection supports the `JCSA` preset (Japan Chu Shogi Association rules with automatic draw adjudication on fourfold repetition via `repetition:fourfold-draw`), `lishogi`, `hachu`, and custom `+`-joined rule options. See [Rule sets](rule-sets.md) for details.
- **AI vs AI**: Configure per-side time limits, thread counts, transposition table sizes, and MultiPV for two bundled `minase` instances and watch automated games with live search output and evaluation graphs.
- **Free play**: Enter legal moves for both sides on the board without starting an engine process. Playing a different legal move from an earlier ply adds a variation branch without deleting existing moves, and branch-switching buttons (for selecting branches without editing or deleting them) appear in the move list whenever a position has multiple continuations.
- **Analysis**: Run continuous `go infinite` MultiPV analysis that follows move navigation and new board moves, updating candidate lines, principal variations, and the evaluation graph without overwriting recorded game results.
- **Mate search**: Run dedicated `go mate` searches (`any` to check for a mate, `shortest` to find a shortest line, or `examine` to inspect defenses and cooks) with `all_royals` or `any_royal` check conditions and configurable extra plies for longer cooks. Searches accept both standard positions with royal pieces on both sides and mate problem diagrams with 1 or 2 royal pieces on the defending side only, and solved lines support interactive or automatic playback of the principal solution and examination notes.
- **Position editor and Mate diagram**: Edit either standard game positions requiring royal pieces for both sides or mate problem diagrams requiring 1 or 2 defending royal pieces. Place pieces from the piece box, move or remove pieces on the board, and toggle the side to move. Clipboard paste accepts 4-field or 5-field extended Shogi Forsyth-Edwards Notation (SFEN) strings and USI `position` commands, while copy exports canonical 5-field extended SFEN strings and USI `position` commands.

Keyboard shortcuts use the `Left` and `Right` arrow keys for the previous and next move, `Home` and `End` to jump to the start or end of the active line, `Ctrl+N` to create a new game record, `Ctrl+O` to open a file, `Ctrl+S` to save, and `Ctrl+Shift+S` to save under a new name (on macOS, use `Cmd` instead of `Ctrl`).
The header bar also provides a toggle for synthesized sounds on moves, promotions, and game end via the Web Audio API, plus a Japanese and English language switch that reloads the interface while keeping the current game record intact.

## Game records and settings storage

Standard game records with royal pieces on both sides are saved as canonical `.json` files (`"format": "minase-chu-kifu"`, `"schema_version": 1`) through native file dialogs, preserving existing variation branches, comments, evaluations, bookmarks, game metadata, and mate-search records.
Mate problem diagrams with royal pieces on the defending side only cannot be saved as canonical `.json` game records in v0.1; copy and paste their canonical 5-field extended SFEN strings to store or share them.

Application settings (window dimensions, interface language, rule set, Human vs AI and AI vs AI engine and clock settings, and sound preference) are stored as versioned JSON in the operating system's application data directory rather than next to the executable:

- **Windows**: `%APPDATA%\net.stepney141.minase\settings.json`
- **macOS**: `~/Library/Application Support/net.stepney141.minase/settings.json`
- **Linux**: `$XDG_DATA_HOME/net.stepney141.minase/settings.json` (or `~/.local/share/net.stepney141.minase/settings.json` when `XDG_DATA_HOME` is unset)

If `settings.json` is unreadable, contains unknown fields, or carries an unsupported schema version at startup, Minase does not overwrite it silently; instead, a recovery dialog lets you either back up the existing file with a timestamped `.bak` suffix and reset to defaults, or exit immediately.

## Release test scope and bundled licenses

Version 0.1 of Minase supports alpha-beta search with the bundled NNUE evaluation network and `go mate` search.
AlphaZero-style Principal Variation Monte Carlo Tree Search (PV-MCTS) and custom external engine registration are not included in v0.1.
For this scope, the release workflow runs an automated end-to-end `--self-test` covering both engine communication and live WebView rendering across all six target archives.

Each `.zip` archive includes `COPYING` (GNU General Public License, version 3 or later, GPL-3.0-or-later), `LICENSE-MIT-minase-core`, `README-DESKTOP.txt`, and `NOTICE.txt`.
`NOTICE.txt` records the `desktop-vX.Y.Z` Corresponding Source tag, Creative Commons Attribution-ShareAlike 4.0 International (CC BY-SA 4.0) attribution for the `ryoko_1kanji` Scalable Vector Graphics (SVG) piece set, and Creative Commons Attribution 4.0 International (CC BY 4.0) attribution for the bundled standard NNUE network, alongside the generated third-party license notices `THIRD-PARTY-LICENSES-DESKTOP.txt`, `THIRD-PARTY-LICENSES-ENGINE.txt`, and `THIRD-PARTY-LICENSES-NPM.txt`.
