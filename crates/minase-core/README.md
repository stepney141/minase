# minase-core

`minase-core` is a Rust library that implements the rules of chu shogi.
It provides the board, pieces, positions, legal-move generation, rule sets, check detection through `Position::is_in_check` and `Position::gives_check`, game adjudication (checkmate, repetition, and bare-king endings), and the SFEN, USI, and CECP move notations.
The library contains no search or evaluation, and it is the rules layer of the [Minase](https://github.com/stepney141/minase) engine.

## Rules

The rules follow the Japan Chu Shogi Association by default.
A rule set can be parsed from a string with `str::parse::<Rules>()`. The string is either a preset (`JCSA`, `lishogi`, or `hachu`, for the Japan Chu Shogi Association, lishogi, and HaChu rules) or a `+`-separated list containing one option each for `lion-counter`, `promotion`, `repetition`, and `exhaustion`, plus optional modifiers (for example, `lion-counter:protected+promotion:standard+repetition:fourfold-draw+exhaustion:standard`).
A preset may also be followed by `+`-separated changes, as in `lishogi+exhaustion:none` (replacing the preset's choice in that group) or `lishogi+no-kirin-promotion-recapture` (removing a modifier).
The rule book that defines each option and cites its sources is [chu-shogi.md](https://github.com/stepney141/minase/blob/master/docs/rules/chu-shogi.md) (Japanese) in the repository.

## Example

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

## Performance

Cargo applies only the profile of the crate being built, so the settings below must go in your own `Cargo.toml`.
Legal-move generation in this crate relies on inlining across its internal functions, and Cargo's default release profile leaves much of it undone.

```toml
[profile.release]
lto = true
codegen-units = 1
```

With both settings, a perft of the initial position to depth 5 ran 1.63 times as fast as with the default release profile (30.1 versus 18.5 million nodes per second on one performance core of an Intel Core Ultra 7 265KF).
LTO accounts for nearly all of the gain; `codegen-units = 1` alone does not help.

## Features

- `invariants`: checks the internal consistency of positions after every move. The crate's own tests always enable it; ordinary builds leave it off.
- `test-util`: exposes internal test positions and helpers in `test_util` for workspace and dependent crates' tests; omitted from the public docs.rs API documentation.

## License

MIT. See [LICENSE-MIT](LICENSE-MIT).
