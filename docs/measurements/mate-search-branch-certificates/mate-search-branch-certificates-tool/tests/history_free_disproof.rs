use std::num::{NonZeroU64, NonZeroUsize};

use minase_core::movegen::CheckContext;
use minase_core::notation::usi;
use minase_core::rng::XorShift64;
use minase_core::{
    Color, DrawReason, Game, GameResult, GameStatus, Move, MoveGenerator, PieceKind, Position,
    Rules, WinReason, parse_sfen, to_sfen,
};

const ATTACKER: Color = Color::Black;
const MAX_PLIES: usize = 5;
const CORNER_ATTACK: &str = "10R1/9K1k/9B2/12/12/12/12/12/12/p11/12/12 b";
const CORNER_DEFENCE: &str = "10Rk/9K2/9B2/12/12/12/12/12/12/p11/12/12 w";
const CORNER_CHECKS: [&str; 4] = ["2a2b", "1b1a", "2b2a", "1a1b"];
const REPETITION_DRAW: GameResult = GameResult::Draw {
    reason: DrawReason::Repetition,
};
const REPETITION_ATTACKER_LOSS: GameResult = GameResult::Win {
    winner: Color::White,
    reason: WinReason::Repetition,
};

fn start(sfen: &str) -> Game {
    Game::from_position(Rules::JCSA, parse_sfen(sfen).unwrap())
}

fn play_usi(game: &mut Game, text: &str) -> (Move, GameStatus) {
    let mv = usi::parse(game.position(), text).unwrap();
    let status = game
        .play(mv)
        .unwrap_or_else(|error| panic!("ply {} ({text}): {error}", game.ply_count() + 1));
    (mv, status)
}

fn candidates(game: &Game, generator: &MoveGenerator) -> Vec<Move> {
    let mut moves = game.legal_moves();
    let position = game.position();
    if position.side_to_move() == ATTACKER {
        let royals = position.royal_pieces(ATTACKER.opposite());
        let mut checks = CheckContext::default();
        moves.retain(|&mv| {
            let captures_last_royal = !royals.is_empty() && {
                let captured = position.captured_squares(mv);
                royals
                    .into_iter()
                    .all(|square| captured.contains(&Some(square)))
            };
            captures_last_royal || checks.gives_check(position, generator, mv)
        });
    }
    moves
}

fn wins_after(game: &mut Game, generator: &MoveGenerator, mv: Move, plies: usize) -> bool {
    let (_, undo) = game.play_with_undo(mv).unwrap();
    let wins = wins_within(game, generator, plies);
    game.unplay(undo);
    wins
}

// 履歴ごとに判定し、攻め方は「いずれか」、受け方は「すべて」で勝ちを決める。
fn wins_within(game: &mut Game, generator: &MoveGenerator, plies: usize) -> bool {
    if let GameStatus::Finished(result) = game.status() {
        return matches!(
            result,
            GameResult::Win {
                winner: ATTACKER,
                ..
            }
        );
    }
    if plies == 0 {
        return false;
    }
    let attacking = game.position().side_to_move() == ATTACKER;
    for mv in candidates(game, generator) {
        let wins = wins_after(game, generator, mv, plies - 1);
        if wins == attacking {
            return wins;
        }
    }
    !attacking
}

#[test]
fn article_31_r1_retained_history_turns_a_two_ply_mate_into_a_draw() {
    let generator = MoveGenerator::new(Rules::JCSA.moves);
    let mut fresh = start(CORNER_DEFENCE);
    let mut retained = start(CORNER_ATTACK);
    // 第24条・第31条R1: 0, 4, 8, 12手目で盤面と手番が一致する。飛車と玉を
    // 動かすだけで成りも捕獲もないため、12手すべて可逆である。黒は毎手王手を
    // 掛け、白は毎手、移した玉が黒の飛車を取れる。双方が継続攻撃側なので
    // 白の12手目 1a1b で引き分ける。
    for text in CORNER_CHECKS.into_iter().cycle().take(11) {
        assert_eq!(
            play_checking_cycle_move(&mut retained, &generator, text).1,
            GameStatus::Ongoing
        );
    }
    assert_eq!(retained.position(), fresh.position());

    // 第21条第3項: 履歴なしなら白玉1aを逃がせるのは1a1bだけ。玉が2aか2bへ
    // 動けば黒玉3bが取り、歩を動かせば飛車が取る。1a1bには2a1aで詰む。
    // 飛車1aには角3cの足があり、2筋の逃げ升には黒玉3b、1筋には飛車が利く。
    // 履歴つきでは1a1bが直ちに引き分ける応手なので、同項dにより11手目では詰まない。
    assert!(!wins_within(&mut fresh, &generator, 1));
    assert!(wins_within(&mut fresh, &generator, 2));
    assert!(
        !wins_within(&mut retained, &generator, 2),
        "the fourth occurrence is a drawing defence, not a two-ply win"
    );
    assert_eq!(play_usi(&mut fresh, "1a1b").1, GameStatus::Ongoing);
    assert_eq!(
        play_usi(&mut fresh, "2a1a").1,
        GameStatus::Finished(GameResult::Win {
            winner: ATTACKER,
            reason: WinReason::Mate
        })
    );
    assert_eq!(
        play_usi(&mut retained, "1a1b").1,
        GameStatus::Finished(REPETITION_DRAW)
    );
}

#[test]
fn article_31_r1_a_nonchecking_prefix_can_turn_a_disproof_into_a_repetition_win() {
    let generator = MoveGenerator::new(Rules::JCSA.moves);
    let mut fresh = start("12/10P1/11k/12/10R1/12/12/12/12/p11/2K9/12 b");
    let mut retained = start("12/10P1/11k/12/11R/12/12/12/12/p11/2K9/12 w");
    let cycle = ["1c1b", "1e2e", "1b1c", "2e1e"];
    // 第8条により、白の1c1bは王手を解消しないが合法である。
    // 第31条R1: この4手で同じ局面に戻り、4回目の出現は12手目となる。
    // すべて可逆手で、白玉は毎手、黒歩2bを取れる。黒の1e2eは白玉1bに
    // 王手を掛けず、移した飛車も白駒を取れない。白だけが継続攻撃側なので白が負ける。
    for text in cycle.into_iter().cycle().take(11) {
        assert_eq!(play_usi(&mut retained, text).1, GameStatus::Ongoing);
    }
    assert_eq!(retained.position(), fresh.position());

    // 履歴なしでは黒の王手2e1eに白の1c2cがあり、2e2c（成りも同じ）には
    // 白の1c2cで飛車を取れる。他に黒の王手や王駒を取る手はなく、1手では勝てない。
    assert!(!wins_within(&mut fresh, &generator, 1));
    assert!(wins_within(&mut retained, &generator, 1));
    assert_eq!(play_usi(&mut fresh, "2e1e").1, GameStatus::Ongoing);
    assert_eq!(
        play_usi(&mut retained, "2e1e").1,
        GameStatus::Finished(GameResult::Win {
            winner: ATTACKER,
            reason: WinReason::Repetition
        })
    );
}

// 閉路の生成には、R1で可逆となる通常の非捕獲手だけを使う。
fn reversible_direct_move(position: &Position, mv: Move) -> bool {
    !mv.promote
        && mv.mid.is_none()
        && position.piece_at(mv.to).is_none()
        && !matches!(
            position.piece_at(mv.from).and_then(|piece| piece.kind()),
            Some(PieceKind::Pawn | PieceKind::Lance)
        )
}

fn play_checking_cycle_move(
    game: &mut Game,
    generator: &MoveGenerator,
    text: &str,
) -> (Move, GameStatus) {
    let mv = usi::parse(game.position(), text).unwrap();
    assert!(
        reversible_direct_move(game.position(), mv),
        "{text} is not reversible"
    );
    assert!(
        candidates(game, generator).contains(&mv),
        "{text} is not an allowed move in a checking history"
    );
    (mv, game.play(mv).unwrap())
}

struct Sample {
    sfen: &'static str,
    cycle: &'static [&'static str],
    repetition: GameResult,
}

fn closed_histories(
    root: &Game,
    generator: &MoveGenerator,
    sample: &Sample,
    inspect: &mut impl FnMut(&Position, &mut Game, &[Move]),
) -> usize {
    let cycle = sample.cycle;
    let mut adjudicated = 0;
    // 位相をずらして始めると、Xではなくその次の局面が先に4回目を迎える履歴も作れる。
    for offset in 0..cycle.len() {
        let mut phase = root.clone();
        for text in &cycle[..offset] {
            assert_eq!(
                play_checking_cycle_move(&mut phase, generator, text).1,
                GameStatus::Ongoing
            );
        }
        let origin = phase.position();
        let mut history = Game::from_position(Rules::JCSA, origin.clone());
        let mut line = Vec::new();
        for index in offset..offset + 4 * cycle.len() {
            let (mv, status) =
                play_checking_cycle_move(&mut history, generator, cycle[index % cycle.len()]);
            line.push(mv);
            // 分岐の照会前に終局は裁定済みなので、継続局面だけを比較する。
            if status != GameStatus::Ongoing {
                break;
            }
            if (index + 1) % cycle.len() == 0 {
                inspect(origin, &mut history, &line);
            }
        }
        assert_eq!(
            history.status(),
            GameStatus::Finished(sample.repetition),
            "cycle from {} starting at offset {offset}: {line:?}",
            sample.sfen
        );
        adjudicated += 1;
    }
    adjudicated
}

fn random_reversible(
    game: &Game,
    generator: &MoveGenerator,
    rng: &mut XorShift64,
) -> Option<Move> {
    let mut moves = candidates(game, generator);
    moves.retain(|&mv| reversible_direct_move(game.position(), mv));
    moves.sort_unstable_by_key(|mv| (mv.from.dense_index(), mv.to.dense_index()));
    NonZeroUsize::new(moves.len()).map(|len| moves[rng.index(len)])
}

fn random_cycle(
    game: &mut Game,
    generator: &MoveGenerator,
    rng: &mut XorShift64,
) -> Option<[Move; 4]> {
    // 両者が無作為に1手ずつ指した後、それぞれ元の升へ戻る。
    // 帰路にも、攻め方の王手と受け方の合法手だけを使う。
    let first = random_reversible(game, generator, rng)?;
    if game.play(first).unwrap() != GameStatus::Ongoing {
        return None;
    }
    let second = random_reversible(game, generator, rng)?;
    if game.play(second).unwrap() != GameStatus::Ongoing {
        return None;
    }
    let reverse = |mv: Move| Move {
        from: mv.to,
        to: mv.from,
        ..mv
    };
    let returning = [reverse(first), reverse(second)];
    for mv in returning {
        if !reversible_direct_move(game.position(), mv)
            || !candidates(game, generator).contains(&mv)
            || game.play(mv).unwrap() != GameStatus::Ongoing
        {
            return None;
        }
    }
    Some([first, second, returning[0], returning[1]])
}

fn adjudication_trace(mut game: Game, line: &[Move]) -> Vec<(String, GameStatus)> {
    let mut trace = Vec::new();
    for &mv in line {
        let text = usi::text_generated(game.position(), mv);
        let status = game.play(mv).unwrap();
        trace.push((text, status));
        if status != GameStatus::Ongoing {
            break;
        }
    }
    trace
}

fn winning_line(mut game: Game, generator: &MoveGenerator, plies: usize) -> Vec<Move> {
    let mut line = Vec::new();
    for remaining in (0..plies).rev() {
        let mv = candidates(&game, generator)
            .into_iter()
            .find(|&mv| wins_after(&mut game, generator, mv, remaining))
            .expect("a forced win must have a winning continuation");
        line.push(mv);
        if game.play(mv).unwrap() != GameStatus::Ongoing {
            break;
        }
    }
    line
}

#[derive(Default)]
struct Coverage {
    compared: usize,
    fresh_no_win: usize,
    lost_wins: usize,
    gained_wins: usize,
    attacker_losses: usize,
    mutual_attack_draws: usize,
    below_reversible_minimum: usize,
    at_least_reversible_minimum: usize,
    defender_roots: usize,
}

#[test]
fn article_31_r1_disproof_is_monotone_in_sampled_checking_histories() {
    let samples = [
        Sample {
            sfen: CORNER_ATTACK,
            cycle: &CORNER_CHECKS,
            repetition: REPETITION_DRAW,
        },
        Sample {
            sfen: CORNER_DEFENCE,
            cycle: &["1a1b", "2a2b", "1b1a", "2b2a"],
            repetition: REPETITION_DRAW,
        },
        Sample {
            sfen: "12/12/11k/12/10R1/12/12/12/12/p11/2K9/12 b",
            // 黒飛車は毎手王手を掛ける。白玉は黒玉から遠く、飛車からも2段以上
            // 離れて逃げるため、白の手は攻撃的着手ではない。
            // 1周が8手なので、2周後のXは12可逆手以上を満たし、まだ対局が続く。
            cycle: &[
                "2e1e", "1c2c", "1e2e", "2c1b", "2e1e", "1b2b", "1e2e", "2b1c",
            ],
            repetition: REPETITION_ATTACKER_LOSS,
        },
    ];
    let generator = MoveGenerator::new(Rules::JCSA.moves);
    let mut rng = XorShift64::new(NonZeroU64::new(0xcafe_f00d).unwrap());
    let mut coverage = Coverage::default();
    let mut counterexample = None;
    for sample in samples {
        let mut root = start(sample.sfen);
        let fresh: [bool; MAX_PLIES] =
            std::array::from_fn(|i| wins_within(&mut root, &generator, i + 1));
        let mut inspect = |origin: &Position, game: &mut Game, history: &[Move]| {
            assert_eq!(game.position(), root.position());
            assert_eq!(game.status(), GameStatus::Ongoing);
            // ここまでに指した手はすべて可逆なので、着手数が可逆手の連続数に等しい。
            let reaches_minimum = game.ply_count() >= 12;
            let defender_root = game.position().side_to_move() != ATTACKER;
            for (i, &without_history) in fresh.iter().enumerate() {
                let r = i + 1;
                let with_history = wins_within(game, &generator, r);
                coverage.compared += 1;
                coverage.fresh_no_win += usize::from(!without_history);
                coverage.lost_wins += usize::from(without_history && !with_history);
                coverage.below_reversible_minimum += usize::from(!reaches_minimum);
                coverage.at_least_reversible_minimum += usize::from(reaches_minimum);
                coverage.defender_roots += usize::from(defender_root);
                if !without_history && with_history {
                    coverage.gained_wins += 1;
                    counterexample.get_or_insert_with(|| {
                        let line = winning_line(game.clone(), &generator, r);
                        let past = Game::from_position(Rules::JCSA, origin.clone());
                        format!(
                            "X: {}; r={r}\nstart: {}\nH: {:?}\nfresh: {:?}\nretained: {:?}",
                            sample.sfen,
                            to_sfen(origin),
                            adjudication_trace(past, history),
                            adjudication_trace(root.clone(), &line),
                            adjudication_trace(game.clone(), &line),
                        )
                    });
                }
            }
        };
        inspect(root.position(), &mut root.clone(), &[]);
        let adjudicated = closed_histories(&root, &generator, &sample, &mut inspect);
        let mut random_histories = 0;
        for laps in [1, 2] {
            for _ in 0..16 {
                let mut game = root.clone();
                let mut line = Vec::with_capacity(4 * laps);
                for _ in 0..laps {
                    let Some(cycle) = random_cycle(&mut game, &generator, &mut rng) else {
                        break;
                    };
                    line.extend(cycle);
                }
                if line.len() == 4 * laps {
                    inspect(root.position(), &mut game, &line);
                    random_histories += 1;
                }
            }
        }
        if sample.repetition == REPETITION_ATTACKER_LOSS {
            coverage.attacker_losses += adjudicated;
        } else {
            coverage.mutual_attack_draws += adjudicated;
        }
        assert!(
            random_histories > 0,
            "no random checking history returned to {}",
            sample.sfen
        );
    }
    println!(
        "compared={} fresh_no_win={} lost_wins={} gained_wins={}",
        coverage.compared, coverage.fresh_no_win, coverage.lost_wins, coverage.gained_wins
    );
    println!(
        "attacker_losses={} mutual_attack_draws={} reversible_lt_12={} reversible_ge_12={} defender_roots={}",
        coverage.attacker_losses, coverage.mutual_attack_draws, coverage.below_reversible_minimum,
        coverage.at_least_reversible_minimum, coverage.defender_roots,
    );
    if let Some(example) = counterexample {
        eprintln!("{example}");
    }
    assert_eq!(
        coverage.gained_wins, 0,
        "a retained history turned a disproof into a win"
    );
    assert!(coverage.compared > 0, "no comparisons ran");
    assert!(
        coverage.fresh_no_win > 0,
        "no history-free disproof was compared"
    );
    assert!(
        coverage.lost_wins > 0,
        "no history prevented a history-free win"
    );
    assert!(coverage.attacker_losses > 0, "no perpetual checker lost");
    assert!(coverage.mutual_attack_draws > 0, "no mutual attack drew");
    assert!(
        coverage.below_reversible_minimum > 0,
        "no history below 12 reversible plies"
    );
    assert!(
        coverage.at_least_reversible_minimum > 0,
        "no history reached 12 reversible plies"
    );
    assert!(
        coverage.defender_roots > 0,
        "no defender-to-move root was compared"
    );
}
