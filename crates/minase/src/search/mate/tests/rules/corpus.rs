use super::*;

const SELF_PLAY: &str = "L0,P0,R1,E0";
const LISHOGI: &str = "lishogi";

struct Fixture {
    source: &'static str,
    rules: &'static str,
    sfen: &'static str,
    moves: &'static str,
    expected: MateStatus,
}

impl Fixture {
    fn root(&self) -> Game {
        let mut game = game(self.sfen, self.rules);
        for text in self.moves.split_whitespace() {
            assert_eq!(
                play(&mut game, text),
                GameStatus::Ongoing,
                "{}",
                self.source
            );
        }
        game
    }
}

// Full replay selected the SFEN immediately after the last capture, promotion, or
// pawn/lance move before each root. R1 starts a new reversible interval there.
// Self-play sources give the archive's time control, pair number, and game index.
const FIXTURES: &[Fixture] = &[
    Fixture {
        source: "ltc/237/0, three plies before mate",
        rules: SELF_PLAY,
        sfen: "7k3l/1c3t2s1ca/1e4t5/10mp/3m4ppp1/12/5P4P1/6P1i3/9+o1P/5T5E/4K3SC1A/11L b - 449 -",
        moves: "4k3l 3i5j 7j8j 5j7h 3l2k",
        expected: MateStatus::Mate,
    },
    Fixture {
        source: "ltc/63/1, five plies before mate",
        rules: SELF_PLAY,
        sfen: "4e7/4c1kc4/5t6/4s1m+l4/12/12/9n2/12/2+p9/12/9E2/10K1 b - 599 -",
        moves: "3k2k",
        expected: MateStatus::NoMate,
    },
    Fixture {
        source: "stc/29/0, three plies before mate",
        rules: SELF_PLAY,
        sfen: "7k1c1l/5tt4a/+P4g1s4/11p/6+h5/12/12/11P/4n3+g3/12/6TT1K1A/11L b - 487 -",
        moves: "3k2k 6e2i 2k3k 5c5d 6k5j 4i3i 3k4l 2i2j 4l4k",
        expected: MateStatus::Mate,
    },
    Fixture {
        source: "stc/237/1, one ply before mate",
        rules: SELF_PLAY,
        sfen: "l3k7/a3s7/5tt5/+A11/12/12/9N2/5M6/7S4/7T3+c/2+h+m8/L4K1C4 w - 602 -",
        moves: "",
        expected: MateStatus::Mate,
    },
    Fixture {
        source: "lishogi/1CO56FuA, five plies before royal capture",
        rules: LISHOGI,
        sfen: "4nk1gscf1/2sgt2t4/2fh8/5+H+Dp4/12/4S7/1D3S3P2/+L4T1PP1C1/2+RP4G1F1/12/4HOQ5/1FC1GKE5 w - 214 -",
        moves: "5b6b 7d6c 8a6a",
        expected: MateStatus::Mate,
    },
    Fixture {
        source: "lishogi/Zz29Azep, five plies before royal capture",
        rules: LISHOGI,
        sfen: "lfcs1ekgscfl/av3x1t3a/m2rdg6/4p1h2N1p/p2p1p6/1p1in1p5/2p9/3IP1H2P2/PPPP1P4PP/MV7FVM/A3TO1T3A/LFCSGKEGSC1L w - 104 -",
        moves: "",
        expected: MateStatus::NoMate,
    },
];

#[test]
fn recorded_endgame_conclusions_agree_with_the_reference_under_table_collisions() {
    let depth = NonZeroU32::new(5).unwrap();
    let mut small = MateSolver::new(1).unwrap();
    let mut large = MateSolver::new(2).unwrap();
    let mut tiny = MateSolver::with_entry_count(16).unwrap();
    for fixture in FIXTURES {
        let game = fixture.root();
        let evidence = match reference(&game, depth.get()) {
            Reference::Proved(_) => MateStatus::Mate,
            Reference::Disproved => MateStatus::NoMate,
            Reference::Unknown => panic!("{}: reference search did not resolve it", fixture.source),
        };
        assert_eq!(evidence, fixture.expected, "{}", fixture.source);
        let run = |solver: &mut MateSolver| {
            solver
                .solve(&game, MateGoal::Any, 20_000, depth, &RUNNING, &ZeroClock)
                .unwrap()
        };
        let reused = run(&mut small);
        assert_eq!(
            reused,
            run(&mut MateSolver::new(1).unwrap()),
            "{}",
            fixture.source
        );
        for (result, allow_unknown) in [
            (reused, false),
            (run(&mut large), false),
            (run(&mut tiny), true),
        ] {
            let actual = result.verified_status();
            assert_eq!(
                result.stats().contradictions(),
                0,
                "{}: {result:?}",
                fixture.source
            );
            if allow_unknown && actual == MateStatus::Unknown {
                continue;
            }
            assert_eq!(actual, evidence, "{}: {result:?}", fixture.source);
            if actual == MateStatus::Mate {
                let mut replay = game.clone();
                for &mv in result.moves() {
                    replay.play(mv).unwrap();
                }
                assert!(
                    matches!(replay.result(), Some(GameResult::Win { winner, .. }) if winner == game.position().side_to_move())
                );
            }
        }
    }
}
