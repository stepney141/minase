use std::num::{NonZeroU64, NonZeroUsize};

use minase_core::{
    Color, PieceCode, PieceKind, PositionBuilder, PromotionRule, Square,
    rng::XorShift64,
    test_util::{position, sq},
};

use super::*;

const OPEN_RULES: Rules = Rules {
    exhaustion: ExhaustionRule::None,
    ..Rules::JCSA
};

fn step(from: Square, to: Square) -> Move {
    Move {
        from,
        mid: None,
        to,
        promote: false,
    }
}

fn distant_kings() -> Position {
    position(
        Color::Black,
        &[
            (sq(0, 0), Color::Black, PieceKind::King),
            (sq(11, 11), Color::White, PieceKind::King),
        ],
    )
}

fn play_open(referee: &mut MateReferee, moves: &[Move]) {
    for &mv in moves {
        assert_eq!(referee.play(mv).unwrap().0, Status::Ongoing, "{mv:?}");
    }
}

fn win(winner: Color, reason: WinReason) -> Status {
    Status::Finished(GameResult::Win { winner, reason })
}

#[test]
fn article_34_2_defender_can_return_to_the_diagram_under_forbid_any() {
    let mut referee = MateReferee::new(
        &distant_kings(),
        Rules {
            repetition: RepetitionRule::ForbidAny,
            ..OPEN_RULES
        }
        .into(),
    );
    assert_eq!(referee.status(), Status::Ongoing);
    play_open(
        &mut referee,
        &[
            step(sq(0, 0), sq(1, 0)),
            step(sq(11, 11), sq(10, 11)),
            step(sq(1, 0), sq(0, 0)),
        ],
    );
    let returns = step(sq(10, 11), sq(11, 11));
    assert!(referee.legal_moves().contains(&returns));
    let (status, undo) = referee.play(returns).unwrap();
    assert_eq!(status, Status::Recurrence { ply: 0 });
    assert!(referee.legal_moves().is_empty());
    let terminal_path = referee.path_keys().to_vec();
    assert_eq!(
        referee.play(step(sq(0, 0), sq(1, 0))).err(),
        Some(PlayError::Illegal)
    );
    assert_eq!(referee.status(), status);
    assert_eq!(referee.ply(), 4);
    assert_eq!(referee.path_keys(), terminal_path);

    referee.unplay(undo);
    play_open(&mut referee, &[step(sq(10, 11), sq(10, 10))]);
    assert_eq!(referee.recurs(&distant_kings()), Some(0));
}

#[test]
fn article_34_2_defender_continuous_check_still_ends_in_a_recurrence() {
    let diagram = position(
        Color::Black,
        &[
            (sq(0, 0), Color::Black, PieceKind::King),
            (sq(11, 11), Color::White, PieceKind::King),
            (sq(0, 5), Color::White, PieceKind::Rook),
        ],
    );
    let mut referee = MateReferee::new(&diagram, OPEN_RULES.into());
    for (king_from, king_to, rook_from, rook_to, expected) in [
        (sq(0, 0), sq(1, 0), sq(0, 5), sq(1, 5), Status::Ongoing),
        (
            sq(1, 0),
            sq(0, 0),
            sq(1, 5),
            sq(0, 5),
            Status::Recurrence { ply: 0 },
        ),
    ] {
        play_open(&mut referee, &[step(king_from, king_to)]);
        assert_eq!(referee.play(step(rook_from, rook_to)).unwrap().0, expected);
        let checked = referee.position();
        assert!(
            checked
                .attackers_to_by(Color::White, king_to, checked.occupied())
                .contains(rook_to)
        );
    }
}

#[test]
fn article_34_2_unregistered_tip_requires_an_exact_match() {
    let diagram = distant_kings();
    let mut referee = MateReferee::new(&diagram, OPEN_RULES.into());
    assert_eq!(referee.recurs(&diagram), Some(0));

    play_open(&mut referee, &[step(sq(0, 0), sq(1, 0))]);
    let tip = referee.position();
    assert_eq!(referee.recurs(tip), Some(1));
    assert_eq!(referee.recurs_with_key(search_key(tip), &diagram), None);
}

#[test]
fn article_34_2_attacker_can_return_to_ply_one() {
    let mut referee = MateReferee::new(&distant_kings(), OPEN_RULES.into());
    play_open(
        &mut referee,
        &[
            step(sq(0, 0), sq(1, 0)),
            step(sq(11, 11), sq(10, 11)),
            step(sq(1, 0), sq(2, 0)),
            step(sq(10, 11), sq(11, 11)),
        ],
    );
    assert_eq!(
        referee.play(step(sq(2, 0), sq(1, 0))).unwrap().0,
        Status::Recurrence { ply: 1 }
    );
}

#[test]
fn article_34_2_position_identity_requires_all_four_article_24_1_fields() {
    fn diagram(side: Color, kind: PieceKind, deferred: bool) -> Position {
        let mut builder = PositionBuilder::new(side);
        for (square, color, kind) in [
            (sq(0, 0), Color::Black, PieceKind::King),
            (sq(11, 11), Color::White, PieceKind::King),
            (sq(4, 8), Color::Black, kind),
        ] {
            builder
                .put(square, PieceCode::new(color, kind).unwrap())
                .unwrap();
        }
        if deferred {
            builder.mark_promotion_deferred(sq(4, 8)).unwrap();
        }
        builder.finish().unwrap()
    }

    let original = diagram(Color::Black, PieceKind::GoldGeneral, false);
    let mut lion_trigger = original.clone();
    lion_trigger.set_lion_capture(Some(sq(6, 6))).unwrap();
    let rules = Rules {
        moves: MoveRules {
            promotion: PromotionRule::OneMoveRecovery,
            ..OPEN_RULES.moves
        },
        ..OPEN_RULES
    };
    let mut referee = MateReferee::new(&original, rules.into());
    play_open(&mut referee, &[step(sq(0, 0), sq(1, 0))]);
    assert_eq!(referee.recurs(&original), Some(0));
    for (difference, other) in [
        (
            "piece",
            diagram(Color::Black, PieceKind::SilverGeneral, false),
        ),
        (
            "side to move",
            diagram(Color::White, PieceKind::GoldGeneral, false),
        ),
        ("lion-capture state", lion_trigger),
        (
            "deferred promotion",
            diagram(Color::Black, PieceKind::GoldGeneral, true),
        ),
    ] {
        assert_eq!(referee.recurs(&other), None, "{difference}");
        // Force a key hit so this also checks the exact comparison, not just the hash.
        assert_eq!(
            referee.seen.lookup(search_key(&original), &other),
            Lookup::Collision,
            "{difference}"
        );
    }
}

fn rook_box() -> Position {
    position(
        Color::Black,
        &[
            (sq(0, 0), Color::White, PieceKind::King),
            (sq(2, 3), Color::Black, PieceKind::King),
            (sq(0, 3), Color::Black, PieceKind::Rook),
            (sq(1, 2), Color::Black, PieceKind::Rook),
        ],
    )
}

#[test]
fn article_34_4_capturing_the_last_royal_still_wins() {
    let mut referee = MateReferee::new(&rook_box(), OPEN_RULES.into());
    let (status, undo) = referee.play(step(sq(0, 3), sq(0, 0))).unwrap();
    assert_eq!(status, win(Color::Black, WinReason::RoyalCapture));
    referee.unplay(undo);
    assert_eq!(referee.status(), Status::Ongoing);
    assert_eq!(referee.position(), &rook_box());
}

#[test]
fn article_34_4_return_to_diagram_overrides_bare_king_win() {
    let diagram = position(
        Color::Black,
        &[
            (sq(0, 0), Color::Black, PieceKind::King),
            (sq(4, 4), Color::Black, PieceKind::GoldGeneral),
            (sq(6, 5), Color::White, PieceKind::King),
        ],
    );
    let rules = Rules::LISHOGI;
    let mut referee = MateReferee::new(&diagram, rules.into());
    assert_eq!(referee.status(), Status::Ongoing);
    // At each intermediate position the gold is adjacent to the bare king (exhaustion:immediate-bare-king).
    play_open(
        &mut referee,
        &[
            step(sq(4, 4), sq(5, 4)),
            step(sq(6, 5), sq(5, 5)),
            step(sq(5, 4), sq(4, 4)),
        ],
    );
    let returns = step(sq(5, 5), sq(6, 5));
    let mut game = Game::from_position(rules, referee.position().clone());
    assert_eq!(
        game.play(returns),
        Ok(GameStatus::Finished(GameResult::Win {
            winner: Color::Black,
            reason: WinReason::BareKing,
        }))
    );
    assert_eq!(
        referee.play(returns).unwrap().0,
        Status::Recurrence { ply: 0 }
    );
}

#[test]
fn article_34_5_only_a_played_reply_can_recur_not_a_hypothetical_mate_reply() {
    let diagram = rook_box();
    let closes_box = step(sq(2, 2), sq(1, 2));
    let returns = step(sq(0, 1), sq(0, 0));
    for royal_capture_only in [false, true] {
        let rules = Rules {
            royal_capture_only,
            ..OPEN_RULES
        };
        let mut referee = MateReferee::new(&diagram, rules.into());
        // With the second rook out of the way, White could escape to file 1,
        // but is allowed to stay in check and move along file 0 instead.
        play_open(
            &mut referee,
            &[step(sq(1, 2), sq(2, 2)), step(sq(0, 0), sq(0, 1))],
        );
        let expected = if royal_capture_only {
            Status::Ongoing
        } else {
            win(Color::Black, WinReason::Mate)
        };
        assert_eq!(
            referee.play(closes_box).unwrap().0,
            expected,
            "royal-capture-only={royal_capture_only}"
        );

        // From the resulting position White could legally return to the diagram,
        // but Black would then capture the king. Use a fresh, unadjudicated Game
        // to demonstrate that reply even when the mate result bars actual play.
        let mut hypothetical = Game::from_position(rules, referee.position().clone());
        hypothetical.play(returns).unwrap();
        assert_eq!(hypothetical.position(), &diagram);
        assert_eq!(
            hypothetical.play(step(sq(0, 3), sq(0, 0))),
            Ok(GameStatus::Finished(GameResult::Win {
                winner: Color::Black,
                reason: WinReason::RoyalCapture,
            }))
        );
        if royal_capture_only {
            assert_eq!(
                referee.play(returns).unwrap().0,
                Status::Recurrence { ply: 0 }
            );
        }
    }
}

#[test]
fn article_34_2_unplay_removes_visited_descendants_and_allows_replay() {
    let diagram = distant_kings();
    let mut referee = MateReferee::new(&diagram, OPEN_RULES.into());
    let first = step(sq(0, 0), sq(1, 0));
    let (_, first_undo) = referee.play(first).unwrap();
    let first_position = referee.position().clone();
    let (_, second_undo) = referee.play(step(sq(11, 11), sq(10, 11))).unwrap();
    referee.unplay(second_undo);
    referee.unplay(first_undo);
    assert_eq!(referee.ply(), 0);
    assert_eq!(referee.path_keys(), &[search_key(&diagram)]);
    assert_eq!(referee.position(), &diagram);
    assert_eq!(referee.recurs(&diagram), Some(0));
    assert_eq!(referee.recurs(&first_position), None);
    assert_eq!(referee.play(first).unwrap().0, Status::Ongoing);
    assert_eq!(
        referee.path_keys(),
        &[search_key(&diagram), search_key(&first_position)]
    );
    assert_eq!(referee.position(), &first_position);
    play_open(
        &mut referee,
        &[step(sq(11, 11), sq(10, 11)), step(sq(1, 0), sq(0, 0))],
    );
    let returns = step(sq(10, 11), sq(11, 11));
    let (status, undo) = referee.play(returns).unwrap();
    assert_eq!(status, Status::Recurrence { ply: 0 });
    referee.unplay(undo);
    assert_eq!(referee.status(), Status::Ongoing);
    assert_eq!(referee.play(returns).unwrap().0, status);
}

#[test]
fn article_34_2_seeded_play_and_undo_match_an_exact_line_scan() {
    let open_zone_with_entry_delay = Rules {
        moves: MoveRules {
            promotion: PromotionRule::ZoneWithEntryDelay,
            ..OPEN_RULES.moves
        },
        ..OPEN_RULES
    };
    let lishogi_without_bare_king = Rules {
        exhaustion: ExhaustionRule::None,
        ..Rules::LISHOGI
    };
    let lion_capture = position(
        Color::Black,
        &[
            (sq(0, 0), Color::Black, PieceKind::King),
            (sq(11, 11), Color::White, PieceKind::King),
            (sq(4, 2), Color::Black, PieceKind::Rook),
            (sq(4, 4), Color::White, PieceKind::Lion),
        ],
    );
    let promotion_entry = position(
        Color::Black,
        &[
            (sq(0, 0), Color::Black, PieceKind::King),
            (sq(11, 11), Color::White, PieceKind::King),
            (sq(4, 7), Color::Black, PieceKind::SilverGeneral),
        ],
    );
    let mut saw_lion_capture = false;
    let mut saw_deferral = false;
    for (seed, rules, diagram) in [
        (17, OPEN_RULES, distant_kings()),
        (123, lishogi_without_bare_king, lion_capture),
        (441, open_zone_with_entry_delay, promotion_entry),
    ] {
        let mut referee = MateReferee::new(&diagram, rules.into());
        let mut reference = Game::from_position(rules, diagram.clone());
        let mut history = vec![diagram];
        let mut undos = Vec::new();
        let mut rng = XorShift64::new(NonZeroU64::new(seed).unwrap());
        let mut saw_recurrence = false;
        assert_path_keys(&referee, &history);
        // Backtrack often enough to sample several branches near each diagram.
        for _ in 0..2048 {
            if !undos.is_empty()
                && (referee.status() != Status::Ongoing
                    || undos.len() >= 16
                    || rng.next().is_multiple_of(2))
            {
                let (undo, reference_undo) = undos.pop().unwrap();
                referee.unplay(undo);
                reference.unplay(reference_undo);
                history.pop();
                assert_eq!(referee.position(), history.last().unwrap());
                assert_path_keys(&referee, &history);
                continue;
            }
            let mut moves = reference.legal_moves();
            moves.sort_unstable_by_key(|mv| (mv.from, mv.mid, mv.to, mv.promote));
            let mv = moves[rng.index(NonZeroUsize::new(moves.len()).unwrap())];
            let (reference_status, reference_undo) = reference.play_with_undo(mv).unwrap();
            let next = reference.position();
            let earlier = history.iter().position(|position| position == next);
            let expected = match (reference_status, earlier) {
                (
                    GameStatus::Finished(
                        result @ GameResult::Win {
                            reason: WinReason::RoyalCapture,
                            ..
                        },
                    ),
                    _,
                ) => Status::Finished(result),
                (_, Some(ply)) => {
                    saw_recurrence = true;
                    Status::Recurrence {
                        ply: u32::try_from(ply).unwrap(),
                    }
                }
                (GameStatus::Finished(result), None) => Status::Finished(result),
                (GameStatus::Ongoing, None) => Status::Ongoing,
            };
            let (actual, undo) = referee.play(mv).unwrap();
            assert_eq!(actual, expected, "seed {seed}, ply {}", history.len());
            assert_eq!(referee.position(), next);
            saw_lion_capture |= referee.position().lion_capture_square().is_some();
            saw_deferral |= !referee.position().promotion_deferred().is_empty();
            history.push(next.clone());
            assert_path_keys(&referee, &history);
            undos.push((undo, reference_undo));
        }
        assert!(saw_recurrence, "seed {seed} never exercised a recurrence");
    }
    assert!(
        saw_lion_capture,
        "never exercised a lion capture by a non-lion"
    );
    assert!(saw_deferral, "never exercised deferred promotion");
}

fn assert_path_keys(referee: &MateReferee, history: &[Position]) {
    assert_eq!(
        referee.path_keys(),
        history.iter().map(search_key).collect::<Vec<_>>()
    );
}

#[test]
fn article_34_4_diagram_during_standard_exhaustion_grace_keeps_next_move_adjudication() {
    let before_grace = position(
        Color::Black,
        &[
            (sq(4, 4), Color::Black, PieceKind::King),
            (sq(0, 0), Color::Black, PieceKind::GoldGeneral),
            (sq(4, 6), Color::White, PieceKind::King),
            (sq(4, 5), Color::White, PieceKind::Pawn),
        ],
    );
    let mut game = Game::from_position(Rules::JCSA, before_grace);
    // White loses its last non-royal piece but can capture Black's king (22.5).
    assert_eq!(game.play(step(sq(4, 4), sq(4, 5))), Ok(GameStatus::Ongoing));
    let mut referee = MateReferee::new(game.position(), Rules::JCSA.into());
    let legal = game.legal_moves();
    assert!(legal.contains(&step(sq(4, 6), sq(4, 5))));
    assert!(legal.contains(&step(sq(4, 6), sq(4, 7))));
    for mv in legal {
        let (status, undo) = referee.play(mv).unwrap();
        let expected = match game.clone().play(mv).unwrap() {
            GameStatus::Ongoing => Status::Ongoing,
            GameStatus::Finished(result) => Status::Finished(result),
        };
        assert_eq!(status, expected, "{mv:?}");
        referee.unplay(undo);
    }
}

#[test]
fn seen_index_distinguishes_a_key_collision_from_a_recurrence() {
    let diagram = distant_kings();
    let mut seen = SeenPositions::default();
    seen.push(&diagram);
    let key = search_key(&diagram);
    assert_eq!(seen.lookup(key, &diagram), Lookup::Recurrence(0));
    assert_eq!(seen.lookup(key ^ 1, &diagram), Lookup::New);
    let mut game = Game::from_position(OPEN_RULES, diagram);
    game.play(step(sq(0, 0), sq(1, 0))).unwrap();
    assert_eq!(seen.lookup(key, game.position()), Lookup::Collision);
}

#[test]
fn key_collision_rolls_back_play_and_discards_the_new_tip_registration() {
    let diagram = distant_kings();
    let mut referee = MateReferee::new(&diagram, OPEN_RULES.into());
    play_open(&mut referee, &[step(sq(0, 0), sq(1, 0))]);
    let tip = referee.position().clone();
    let tip_key = search_key(&tip);
    let collides = step(sq(11, 11), sq(11, 10));
    let mut game = Game::from_position(OPEN_RULES, tip.clone());
    game.play(collides).unwrap();
    let child_key = search_key(game.position());

    // Model an ancestor with the child's key, without altering either position.
    referee.seen.plies.insert(child_key, 0);
    assert_eq!(referee.play(collides).err(), Some(PlayError::KeyCollision));
    assert_eq!(referee.position(), &tip);
    assert_eq!(referee.ply(), 1);
    assert_eq!(referee.path_keys(), &[search_key(&diagram), tip_key]);
    assert_eq!(referee.status(), Status::Ongoing);
    assert_eq!(referee.seen.lookup(tip_key, &tip), Lookup::New);

    referee.seen.plies.remove(&child_key);
    play_open(
        &mut referee,
        &[step(sq(11, 11), sq(10, 11)), step(sq(1, 0), sq(0, 0))],
    );
    assert_eq!(
        referee.play(step(sq(10, 11), sq(11, 11))).unwrap().0,
        Status::Recurrence { ply: 0 }
    );
}

#[test]
fn article_34_3_illegal_movement_leaves_the_line_unchanged() {
    let diagram = distant_kings();
    let mut referee = MateReferee::new(&diagram, OPEN_RULES.into());
    assert_eq!(
        referee.play(step(sq(0, 0), sq(2, 0))).err(),
        Some(PlayError::Illegal)
    );
    assert_eq!(referee.position(), &diagram);
    assert_eq!(referee.path_keys(), &[search_key(&diagram)]);
    assert_eq!(
        referee.seen.lookup(search_key(&diagram), &diagram),
        Lookup::New
    );
    assert_eq!(
        referee.play(step(sq(0, 0), sq(1, 0))).unwrap().0,
        Status::Ongoing
    );
}

#[test]
fn article_34_3_illegal_movement_preserves_an_existing_tip_registration() {
    let diagram = distant_kings();
    let mut referee = MateReferee::new(&diagram, OPEN_RULES.into());
    let first = step(sq(0, 0), sq(1, 0));
    let (status, undo) = referee.play(first).unwrap();
    assert_eq!(status, Status::Ongoing);
    referee.unplay(undo);

    assert_eq!(
        referee.play(step(sq(0, 0), sq(2, 0))).err(),
        Some(PlayError::Illegal)
    );
    assert_eq!(
        referee.seen.lookup(search_key(&diagram), &diagram),
        Lookup::Recurrence(0)
    );
    play_open(
        &mut referee,
        &[
            first,
            step(sq(11, 11), sq(10, 11)),
            step(sq(1, 0), sq(0, 0)),
        ],
    );
    assert_eq!(
        referee.play(step(sq(10, 11), sq(11, 11))).unwrap().0,
        Status::Recurrence { ply: 0 }
    );
}

#[test]
fn article_34_6_rules_conversion_keeps_everything_except_game_repetition() {
    let modified_moves = MoveRules {
        promotion: PromotionRule::ZoneWithEntryDelay,
        ..Rules::JCSA.moves
    };
    for rules in [
        Rules::JCSA,
        Rules {
            moves: modified_moves,
            ..Rules::JCSA
        },
        Rules {
            exhaustion: ExhaustionRule::None,
            ..Rules::JCSA
        },
        Rules {
            royal_capture_only: true,
            ..Rules::JCSA
        },
    ] {
        let expected = MateRules {
            moves: rules.moves,
            royal_capture_only: rules.royal_capture_only,
            exhaustion: rules.exhaustion,
            check: crate::search::mate::MateCheck::AllRoyals,
        };
        assert_eq!(MateRules::from(rules), expected);
        for repetition in [RepetitionRule::ForbidAny, RepetitionRule::ForbidFourth] {
            assert_eq!(
                MateRules::from(Rules {
                    repetition,
                    ..rules
                }),
                expected
            );
        }
    }
}
