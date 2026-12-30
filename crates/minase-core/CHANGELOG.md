## minase-core-v0.7.0 (2026-12-30)

minase-core 0.7.0 replaces rule codes such as `L0,P0,R1,E0` with English rule options: a rule-set string is now a preset (`JCSA`, `lishogi`, or the new `hachu`), a preset followed by `+`-separated changes (for example, `lishogi+exhaustion:none`), or a complete `+`-separated option list.
Parse it with `str::parse::<Rules>()`, whose only error type is `RuleSetParseError`; `RuleCode`, `RuleCodeParseError`, `RulesError`, `parse_rule_set`, and `Rules::from_codes` are removed, `RulePreset` and `Rules::HACHU` are added, and `Rules` always displays the canonical option list.
The variants of the rule enums and of `SearchRepetition`, and the fields of `MoveRules` and `Rules`, are renamed after the behavior they describe, and `LionRule` gains `ProtectedNonLion` in place of the former `L4` flag.
`Position::validate` now also rejects overlapping kind bitboards and a lion-capture square occupied by the side to move, and the SFEN and USI move parsers return the documented errors for malformed promotion markers.

### Features

- **rules:** Replace rule codes with English rule options (**breaking**)
- **rules:** Accept a leading preset followed by changes in rule-set strings (**breaking**)

### Bug fixes

- **core:** Reject overlapping kind bitboards and a lion-capture square held by the side to move in validate
- **notation:** Classify promotion marker errors as documented

### Refactoring

- **movegen:** Remove the unused CaptureCache::capacity (**breaking**)
- **rules:** Name rule types by behaviour and make the lion rule a three-way choice (**breaking**)

## minase-core-v0.6.1 (2026-12-24)

minase-core 0.6.1 adds `MoveGenerator::generate_checking_moves`, which appends only the position-legal moves that give check or capture all remaining opponent royals, in the same order as `MoveGenerator::generate_moves`.
When the opponent has a single royal that is not under attack, generation is restricted to the squares whose changes can create an attack on that royal instead of covering the whole board, and the engine's mate search calls the function in df-pn attack nodes.
The second item listed below belongs to the engine's mate search and adds only adjudication tests to this crate.

### Performance

- **mate:** Generate check-only moves in df-pn attack nodes
- **mate:** Close back edges and share verified lower bounds while restoring lines and checking cooks

## minase-core-v0.6.0 (2026-12-16)

minase-core 0.6.0 adds reversible play to `Game`: `Game::play_with_undo` returns a `GameUndo` token and `Game::unplay` restores the board position, repetition history, piece-exhaustion grace counter, ply count, repetition keys, and game result in place.
Callers that explore game trees can now advance and rewind a single `Game` instead of cloning it at every node, while `Game::play` delegates to `play_with_undo` and preserves all existing adjudication and hash behavior.

### Features

- **core,search:** Add reversible Game play and use it in the mate verifier

## minase-core-v0.5.0 (2026-12-12)

minase-core 0.5.0 awards the royal-capture win only when a move captures the opponent's last royal piece: `Game::play` no longer ends the game with `WinReason::RoyalCapture` when the opponent had no royal piece before the move.
A game can therefore start from a mate problem that omits the attacking side's king, and games in which both sides start with a royal piece are adjudicated as before.
The feature listed below belongs to the engine's mate search and adds only a test of `gives_check` to this crate.

### Features

- **search:** Support two defending royals in mate search (**breaking**)

### Bug fixes

- **mate:** Accept mate problems without an attacking royal (**breaking**)

## minase-core-v0.4.0 (2026-12-10)

minase-core 0.4.0 records only the square where a non-lion captured a lion and derives from the board whether the capturer promoted to a lion.
It removes `Position::lion_taken_by_non_lion()` and `LionTrigger`; use `Position::lion_capture_square()` and the new `Position::lion_capturer_promoted_to_lion()`. `Undo::previous_lion_taken` is now `Option<Square>`.
Hash keys of positions with such a capture record or with deferred promotions differ from 0.3.1, and existing teacher data stays readable.

### Refactoring

- **position:** Derive the lion-capturer promotion from the board (**breaking**)
- **search:** Test search, evaluation, and position decisions at the stage that makes them
- Forbid clock reads and timed waits through clippy and allow each remaining one with a reason
- Move test-only functions and imports into test child modules

## minase-core-v0.3.1 (2026-11-27)

minase-core 0.3.1 speeds up the reverse attack lookup (`Position::attackers_to_by`) and `PieceCode::kind` by reading 256-entry tables indexed by the piece code; every result is unchanged.
It adds `PieceCode::table_index`, which returns the piece code as an index for such tables; the index values are not a stable contract.

### Performance

- **movegen:** Look up attacker slide masks and kind bits by piece code
- **core:** Decode PieceCode::kind with a 256-entry table

## minase-core-v0.3.0 (2026-11-20)

### Features

- **search:** Prove MCTS nodes whose side to move can capture the last royal
- **core:** Add a shuffled initial setup for zero self-play start positions
- **datagen:** Exclude checks, screen openings, adjudicate decided games, and generate under lishogi

### Bug fixes

- **search:** Adjudicate MCTS leaves with the referee before the repetition approximation

### Performance

- **game:** Judge royal captures and attacking moves without full generation
- **game:** Stop stalemate and mate judgement at the first escape
- **movegen:** Look up slider attackers by their first blocker
- **movegen:** Judge ordinary-piece legality without generating moves
- **movegen:** Share the attack state among check tests of a node
- **movegen:** Skip lion and capture checks when generating quiet moves
- **movegen:** Find capture targets from the first blockers of the rays
- **search:** Narrow attacker lookups and reuse attacker data in SEE
- **movegen:** Select pawn and go-between origins by shifting destinations
- **search:** Share the transposition move legality within a node

### Refactoring

- **rules:** Rename the engine-default rule set to JCSA (**breaking**)

  The rule set name `engine-default` is no longer accepted; write `JCSA`. `Rules::ENGINE_DEFAULT` is now `Rules::JCSA`, and `Game::with_default_rules()` is removed; call `Game::new(Rules::JCSA)`.

## minase-core-v0.2.0 (2026-10-23)

### Features

- **core:** Classify root moves by the R1 repetition adjudication
- **search:** Score R1 repetitions inside the tree by the attacking side
- **search:** Skip the moves that R2 and R3 forbid inside the tree (**breaking**)

  `Game::search_key_history` is replaced by `Game::repetition_key_history`, whose values depend on the repetition rule.

- **movegen:** Tell whether a move gives check
- **search:** Order quiet moves by the full Stockfish history sum
- **search:** Score quiet checks by direct check squares

### Bug fixes

- **core:** Adjudicate piece exhaustion as in the 16th edition rules (**breaking**)

  Games under the standard exhaustion rule (E0) can end differently: an immediate win after a non-capturing pawn or go-between promotion now waits for the opponent's reply, and a king plus prince against a lone royal is now exhaustion rather than a continued game.

- **movegen:** Judge a lion's foot by the guard on the lion's square (**breaking**)

  Under L0, a lion, horned falcon, or soaring eagle can no longer recapture a protected lion on the first step of a two-step move (including igui), even if its second step blocks or captures the protecting piece.

- **core:** Treat a move that ends the game in a draw as escaping mate (**breaking**)

  Without E1, a position in which the side in check can end the game at once in a draw (by R1 repetition, the article 22 item 8 bare-royals draw, or the E3 draw) is no longer adjudicated as mate.

- **core:** Draw bare royals even with a far-rank immobile pawn or lance (**breaking**)

  Under E0, a position with one royal each plus only immobile far-rank pawns or lances is now an automatic draw instead of a continued game.

- **core:** Ignore dead pieces in exhaustion and require safe royals for its draw (**breaking**)

  Under E0, a side whose only other pieces besides one non-royal piece are dead far-rank pawns or lances now wins by exhaustion, and one royal each with a royal under attack is no longer an immediate draw.

### Refactoring

- **search:** Drop the test-only probes from the production sources

## minase-core-v0.1.1 (2026-10-04)

### Documentation

- Recommend LTO and one codegen unit in dependent crates

  Cargo builds a dependency with the dependent's profile, and with Cargo's default release profile legal-move generation runs at about 61% of its speed with LTO. The README now gives the profile to put in the dependent's own `Cargo.toml`.

- Add crates.io keywords and categories

## minase-core-v0.1.0 (2026-10-04)

### Refactoring

- Split the library into the minase-core crate (**breaking**)

  The rules library moved out of `minase` into this crate. Library types moved from `minase::` to `minase_core::` (for example, `minase::Position` is now `minase_core::Position`), and the former `minase::core::` modules sit directly under `minase_core::`.


