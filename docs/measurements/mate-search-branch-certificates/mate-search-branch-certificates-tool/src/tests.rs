use crate::generation_check::{self, Candidate, HintUse};
use crate::graph::{Board, Branch, Outcome, Ply, Role, State, Stop, Visits};
use crate::hints::{HintMode, Hints};
use crate::pn;
use crate::retro::{
    self, ExitMode, Frontier, Options, PnNumbers, PnReplyOrder, PnStall, ReplyOrder, SearchEnd,
    Strategy,
};
use crate::verify::{Claim, Rejection, Sharing, Verifier};

#[derive(Clone, Copy)]
enum End {
    To(usize),
    Win,
    Safe,
}
use End::{Safe, To, Win};
use Role::{Attack, Defend};

fn solve_row<B: Board>(
    board: &B,
    branch: &Branch<'_, B, impl Fn(&B::Key) -> Option<Ply>>,
    verifier: &mut Verifier<B::Key>,
    hints: &mut Hints<B::Move>,
    attempt: crate::Attempt,
    observe: impl FnMut(&B::Key, Ply, B::Move),
) -> serde_json::Value {
    crate::solve(board, branch, verifier, hints, attempt, observe).unwrap()
}

#[test]
fn checkpoint_captures_the_insertion_before_the_next_work_without_changing_the_search() {
    use std::num::NonZeroUsize;

    let graph = Tiny(&[
        (Attack, &[(0, To(1))]),
        (Defend, &[(1, To(2))]),
        (Attack, &[(2, Safe)]),
    ]);
    let run = |limit: Option<usize>| {
        solve_row(
            &graph,
            &branch(&entry(), |_| None),
            &mut Verifier::default(),
            &mut Hints::new(),
            crate::Attempt {
                visits: 100,
                vertices: 20,
                checkpoint_vertices: limit.and_then(NonZeroUsize::new),
                options: Options {
                    strategy: Strategy::ProofNumbers,
                    pn_reply_order: PnReplyOrder::Closing,
                    ..Options::default()
                },
                ..crate::Attempt::default()
            },
            |_, _, _| {},
        )
    };
    let plain = run(None);
    let measured = run(Some(2));
    assert!(plain.get("checkpoint").is_none());
    assert!(run(Some(3))["checkpoint"].is_null());
    for field in ["result", "reason", "vertices", "visits"] {
        assert_eq!(measured[field], plain[field]);
    }

    let checkpoint = &measured["checkpoint"];
    assert_eq!(checkpoint["vertices"], 2);
    // The entrance, the root entry and opening its reply cost three visits.
    // Ranking that reply costs one more; no propagation or checking has run.
    assert_eq!(checkpoint["visits"], serde_json::json!({
        "generation_entries": 3,
        "reply_order_entries": 1,
        "reply_probes_in_generation": 1,
        "evasion_candidates_not_charged": 1,
        "short_mate_probe_entries": 0,
        "timed_repair_entries_in_generation": 0,
        "propagation_parents": 0,
        "verification_entries": 0,
        "total": 4,
    }));
    let sizes = pn::sizes::<Tiny>();
    let bytes = 4 * (sizes["vertex"].as_u64().unwrap() + sizes["edge"].as_u64().unwrap())
        + 4 * (sizes["index_entry"].as_u64().unwrap() + 1) + 16
        + 2 * crate::graph::key_bytes::<usize>() as u64;
    assert_eq!(checkpoint["counted_bytes"], bytes);
}

#[test]
fn checkpoint_options_require_a_positive_target_and_unbounded_pn_on_every_selected_branch() {
    let parse = |args: &[&str]| {
        crate::parse_options(&args.iter().map(std::ffi::OsString::from).collect::<Vec<_>>())
            .map(|(campaign, _)| campaign)
    };
    assert!(parse(&["--strategy", "pn", "--checkpoint-vertices", "0"]).is_err());
    let retro = parse(&["--checkpoint-vertices", "1"]).unwrap();
    assert!(crate::validate_search_options("batch", &retro).is_err());

    let pn = parse(&["--strategy", "pn", "--checkpoint-vertices", "1", "--finite-window", "12"]).unwrap();
    assert!(crate::validate_search_options("finite", &pn).is_err());
    assert!(crate::validate_search_options("probe", &pn).is_ok());
    assert!(pn.validate_checkpoint_branches(100, [3, 88]).is_err());
    assert!(pn.validate_checkpoint_branches(100, [3, 87]).is_ok());
}

struct Tiny(&'static [(Role, &'static [(u8, End)])]);
const NON_EVASION: u8 = u8::MAX - 1;

impl Board for Tiny {
    type Key = usize;
    type Move = u8;
    type Cursor = usize;

    fn role(&self, key: &usize) -> Role {
        self.0[*key].0
    }

    fn key(&self, cursor: &usize) -> usize {
        *cursor
    }

    fn resume(&self, key: &usize, _: Option<&usize>) -> usize {
        *key
    }

    fn attacks(&self, cursor: &usize) -> Vec<u8> {
        self.replies(cursor)
    }

    fn replies(&self, cursor: &usize) -> Vec<u8> {
        self.0[*cursor].1.iter().map(|&(mv, _)| mv).collect()
    }

    fn can_capture_last_royal(&self, cursor: &usize) -> bool {
        self.0[*cursor].1.iter().any(|&(mv, _)| mv == u8::MAX)
    }

    fn move_bytes(&self, mv: u8) -> [u8; 4] {
        [mv, 0, 0, 0]
    }

    fn order_evasions(&self, _: &usize, moves: &mut [u8]) -> usize {
        moves.iter().take_while(|&&mv| mv != NON_EVASION).count()
    }

    fn visit<T, C>(
        &self,
        cursor: &mut usize,
        mv: u8,
        context: &mut C,
        _: impl Fn(&mut C) -> Result<(), Stop>,
        ongoing: impl FnOnce(&mut usize, &mut C) -> Result<T, Stop>,
    ) -> Result<Outcome<T>, Stop> {
        let (_, end) = self.0[*cursor]
            .1
            .iter()
            .find(|&&(legal, _)| legal == mv)
            .ok_or(Stop::IllegalMove)?;
        match *end {
            To(mut key) => ongoing(&mut key, context).map(Outcome::Ongoing),
            Win => Ok(Outcome::AttackerWin),
            Safe => Ok(Outcome::SafeTerminal),
        }
    }
}

#[test]
fn segmented_growth_preserves_offsets_and_checks_the_next_segment_before_allocating() {
    use crate::generation_resources::Array;
    use crate::resources::Memory;

    let exact = 4 * size_of::<Vec<u64>>() + 8 * size_of::<u64>();
    for budget in [exact - 1, exact] {
        let mut memory = Memory::new(Some(budget), 0);
        let mut array = Array::<u64, 4>::new(true);
        array.reserve(&mut memory, 4).unwrap();
        for value in [101, 103, 107, 109] {
            array.push(value);
        }
        if budget < exact {
            assert_eq!(array.reserve(&mut memory, 1), Err(Stop::MemoryBudget));
            assert_eq!(array.capacity(), 4);
            assert_eq!(array.iter().copied().collect::<Vec<_>>(), [101, 103, 107, 109]);
        } else {
            array.reserve(&mut memory, 1).unwrap();
            array.push(113);
            assert_eq!(array.iter().copied().collect::<Vec<_>>(), [101, 103, 107, 109, 113]);
        }
    }
}

#[test]
fn pn_reply_table_growth_obeys_the_budget_in_both_key_layouts() {
    use std::rc::Rc;

    let graph = Tiny(&[(Attack, &[(0, To(1))]), (Defend, &[(1, Safe)])]);
    let sizes = pn::sizes::<Tiny>();
    let graph_arrays = 4 * (sizes["vertex"].as_u64().unwrap() as usize
        + sizes["edge"].as_u64().unwrap() as usize);
    let map = 4 * (size_of::<(Rc<usize>, u8)>() + 1) + 16;
    let key = 3 * size_of::<usize>();
    for (packed_keys, arena) in [(false, 0), (true, size_of::<usize>() + 4 * 2 * size_of::<usize>())] {
        // One graph index plus a separate reply table; only packed vertices
        // need both an arena entry and a separately allocated emitted key.
        let table_boundary = graph_arrays + map + if packed_keys { arena } else { key } + map;
        let exact = table_boundary + if packed_keys { key } else { 0 };
        let run = |budget| pn::generate(
            &graph,
            &pn_branch(&entry(), |_| None, false),
            |_, _, _| {},
            pn::Guide { hints: None, reply_candidates: None },
            Options { packed_keys, ..Options::default() },
            20,
            &mut Visits::new(100).with_memory_budget(Some(budget), 0),
        );
        let denied = run(table_boundary - 1);
        assert_eq!(denied.end, SearchEnd::Stopped(Stop::MemoryBudget));
        assert_eq!(denied.stats.vertices, 1);
        assert_eq!(denied.replies.capacity(), 0);
        let permitted = run(exact);
        assert_eq!(permitted.end, SearchEnd::Closed);
        assert_eq!(permitted.replies.get(&1), Some(&1));
        assert_eq!(permitted.stats.resources.peak_bytes, exact);
    }
}

#[test]
fn retained_reply_savings_are_visible_with_many_untried_replies() {
    use crate::graph::PackedKey;

    // 180 defending vertices each offer 231 replies, but only the first
    // avoids an immediate loss. A narrow surviving line ends safely.
    struct Wide;
    const LAST: u16 = 360;

    #[derive(Clone, Eq, Hash, PartialEq)]
    struct Key([u16; 64]);

    impl PackedKey for Key {
        fn pack(&self, out: &mut [u8; 182]) -> usize {
            out[..2].copy_from_slice(&self.0[0].to_le_bytes());
            2
        }

        fn unpack(input: &[u8]) -> Self {
            Self([u16::from_le_bytes(input.try_into().unwrap()); 64])
        }
    }

    impl Board for Wide {
        type Key = Key;
        type Move = u8;
        type Cursor = u16;

        fn role(&self, key: &Key) -> Role {
            if key.0[0] % 2 == 0 { Role::Attack } else { Role::Defend }
        }
        fn key(&self, cursor: &u16) -> Key { Key([*cursor; 64]) }
        fn resume(&self, key: &Key, _: Option<&u16>) -> u16 { key.0[0] }
        fn attacks(&self, _: &u16) -> Vec<u8> { vec![0] }
        fn replies(&self, _: &u16) -> Vec<u8> { (0..=230).collect() }
        fn can_capture_last_royal(&self, _: &u16) -> bool { false }
        fn move_bytes(&self, mv: u8) -> [u8; 4] { [mv, 0, 0, 0] }

        fn visit<T, C>(
            &self,
            cursor: &mut u16,
            mv: u8,
            context: &mut C,
            _: impl Fn(&mut C) -> Result<(), Stop>,
            ongoing: impl FnOnce(&mut u16, &mut C) -> Result<T, Stop>,
        ) -> Result<Outcome<T>, Stop> {
            if mv != 0 {
                Ok(Outcome::AttackerWin)
            } else if *cursor == LAST {
                Ok(Outcome::SafeTerminal)
            } else {
                ongoing(&mut (*cursor + 1), context).map(Outcome::Ongoing)
            }
        }
    }

    let board = Wide;
    let before = board.state(&0);
    let pn_run = |options| pn::generate(
        &board,
        &Branch { before: &before, departure: 0, ply: 1, exit: |_: &Key| None },
        |_, _, _| {},
        pn::Guide { hints: None, reply_candidates: None },
        options,
        usize::from(LAST),
        &mut Visits::new(200_000),
    );
    let base = Options::default();
    let expected = pn_run(base);
    assert_eq!(expected.end, SearchEnd::Closed);
    assert_eq!(expected.stats.vertices, usize::from(LAST));
    assert_eq!(expected.replies.len(), usize::from(LAST / 2));
    for options in [
        Options { segmented: true, ..base },
        Options { packed_keys: true, ..base },
        Options { regenerate_replies: true, ..base },
    ] {
        let candidate = pn_run(options);
        assert_eq!(candidate.end, SearchEnd::Closed);
        assert!(candidate.replies == expected.replies);
        assert!(
            candidate.stats.resources.peak_bytes <= expected.stats.resources.peak_bytes,
            "segmented={}, packed={}, regenerated={}: {} > {}",
            options.segmented, options.packed_keys, options.regenerate_replies,
            candidate.stats.resources.peak_bytes, expected.stats.resources.peak_bytes,
        );
    }

    let retro_run = |regenerate_replies| retro::generate(
        &board,
        &Branch { before: &before, departure: 0, ply: 1, exit: |_: &Key| None },
        |_, _, _| {},
        Options { regenerate_replies, ..base },
        None,
        usize::from(LAST),
        &mut Visits::new(200_000),
    );
    let stored = retro_run(false);
    let regenerated = retro_run(true);
    assert_eq!(stored.end, SearchEnd::Closed);
    assert_eq!(regenerated.end, SearchEnd::Closed);
    assert!(
        regenerated.stats.resources.peak_bytes < stored.stats.resources.peak_bytes,
        "regenerated {} >= stored {}",
        regenerated.stats.resources.peak_bytes, stored.stats.resources.peak_bytes,
    );
}

#[test]
fn retro_segments_only_large_arrays_not_per_vertex_adjacency() {
    let graph = Tiny(&[
        (Attack, &[(0, To(1))]),
        (Defend, &[(1, To(2))]),
        (Attack, &[(2, Safe)]),
    ]);
    let result = retro::generate(
        &graph,
        &branch(&entry(), |_| None),
        |_, _, _| {},
        Options { exit: ExitMode::Timed, segmented: true, ..Options::default() },
        None,
        20,
        &mut Visits::new(100),
    );
    assert_eq!(result.end, SearchEnd::Closed);
    let r = result.stats.resources;
    assert_eq!(r.edges_len, 2);
    // A single forward link and its reverse, each in a small Vec.
    assert_eq!(r.edges_capacity, 8);
}

#[test]
fn compact_key_uses_the_complete_position_and_round_trips_it() {
    use crate::graph::PackedKey;
    use minase_core::{Color, PieceCode, PieceKind, PositionBuilder, Square};

    let position = |side, file, deferred, lion, extra| {
        let mut builder = PositionBuilder::new(side);
        let pawn = Square::new(file, 8).unwrap();
        for (square, color, kind) in [
            (Square::new(0, 0).unwrap(), Color::Black, PieceKind::King),
            (Square::new(11, 11).unwrap(), Color::White, PieceKind::King),
            (pawn, Color::Black, PieceKind::Pawn),
        ] {
            builder.put(square, PieceCode::new(color, kind).unwrap()).unwrap();
        }
        if deferred {
            builder.mark_promotion_deferred(pawn).unwrap();
        }
        if let Some(piece) = extra {
            builder.put(Square::new(5, 5).unwrap(), piece).unwrap();
        }
        let mut position = builder.finish().unwrap();
        if lion {
            position.set_lion_capture(Square::new(3, 3)).unwrap();
        }
        crate::chu::Key::from_position(&position)
    };
    let distinct = [
        position(Color::Black, 5, false, false, None),
        position(Color::Black, 6, false, false, None),
        position(Color::White, 5, false, false, None),
        position(Color::Black, 5, false, true, None),
        position(Color::Black, 5, true, false, None),
        // A natural dragon king and a promoted rook move alike, but are
        // distinct positions. Replacing just the piece kind differs as well.
        position(Color::Black, 5, false, false, PieceCode::new(Color::White, PieceKind::DragonKing)),
        position(Color::Black, 5, false, false, PieceCode::new_promoted(Color::White, PieceKind::DragonKing)),
        position(Color::Black, 5, false, false, PieceCode::new(Color::White, PieceKind::DragonHorse)),
    ];
    let mut encodings = Vec::new();
    for key in distinct {
        let mut bytes = [0; 182];
        let len = key.pack(&mut bytes);
        assert!(crate::chu::Key::unpack(&bytes[..len]) == key);
        assert!(!encodings.iter().any(|prior: &Vec<u8>| prior == &bytes[..len]));
        encodings.push(bytes[..len].to_vec());
    }
}

#[test]
fn packed_index_checks_collisions_and_reserves_before_publishing() {
    use crate::generation_resources::Keys;
    use crate::graph::PackedKey;
    use crate::resources::Memory;
    use std::hash::{Hash, Hasher};

    #[derive(Clone, Eq, PartialEq)]
    struct Collision(u8);
    impl Hash for Collision {
        fn hash<H: Hasher>(&self, state: &mut H) { 0.hash(state); }
    }
    impl PackedKey for Collision {
        fn pack(&self, output: &mut [u8; 182]) -> usize { self.0.pack(output) }
        fn unpack(input: &[u8]) -> Self { Self(u8::unpack(input)) }
    }

    // Minimum 8-byte arena, four 16-byte directory entries and a four-bucket table.
    let first = 8 + 4 * 16 + (4 * 17 + 16);
    let mut denied = Keys::new(true);
    assert!(matches!(
        denied.insert(&mut Memory::new(Some(first - 1), 0), Collision(3), 0, true),
        Err(Stop::MemoryBudget)
    ));
    assert_eq!(denied.find(&Collision(3)), None);

    let mut keys = Keys::new(true);
    let mut memory = Memory::new(Some(first), 0);
    keys.insert(&mut memory, Collision(3), 0, true).unwrap();
    keys.insert(&mut memory, Collision(9), 1, true).unwrap();
    assert_eq!(keys.find(&Collision(3)), Some(0));
    assert_eq!(keys.find(&Collision(9)), Some(1));
    assert_eq!(keys.find(&Collision(8)), None);
}

#[test]
fn memory_layouts_preserve_results_visits_and_replies_in_both_generators() {
    let graph = Tiny(&[
        (Attack, &[(0, To(1))]),
        (Defend, &[(1, To(2)), (2, To(3)), (NON_EVASION, Win)]),
        (Attack, &[(3, Win)]),
        (Attack, &[(4, To(1)), (5, Safe)]),
    ]);
    let before = entry();
    let mut hints = Hints::new();
    hints.add(0, 2).unwrap();
    for closing in [false, true] {
        for proof_numbers in [false, true] {
            let base = Options {
                exit: ExitMode::Timed,
                pn_reply_order: if closing { PnReplyOrder::Closing } else { PnReplyOrder::Generation },
                reply_order: if closing { ReplyOrder::Closing } else { ReplyOrder::Evasions },
                ..Options::default()
            };
            let run = |options, budget| {
                let mut visits = Visits::new(100).with_memory_budget(budget, 0);
                let mut opened = Vec::new();
                let observe = |key: &usize, _, mv| opened.push((*key, mv));
                let generated = if proof_numbers {
                    pn::generate(
                        &graph, &pn_branch(&before, |_| None, false), observe,
                        pn::Guide { hints: Some(&hints), reply_candidates: None },
                        options, 20, &mut visits,
                    )
                } else {
                    retro::generate(
                        &graph, &branch(&before, |_| None), observe, options, None, 20, &mut visits,
                    )
                };
                (generated, (visits.search, visits.propagation, visits.probe), opened)
            };
            let (expected, visits, opened) = run(base, None);
            assert_eq!(expected.end, SearchEnd::Closed);
            assert_eq!(expected.replies.get(&1), Some(&2));
            for options in [
                Options { segmented: true, ..base },
                Options { packed_keys: true, ..base },
                Options { regenerate_replies: true, ..base },
            ] {
                let (candidate, work, order) = run(options, None);
                assert_eq!(candidate.end, expected.end);
                assert_eq!(candidate.stats.vertices, expected.stats.vertices);
                assert_eq!(work, visits);
                assert_eq!(candidate.replies, expected.replies);
                assert_eq!(order, opened);
                let peak = candidate.stats.resources.peak_bytes;
                assert_eq!(run(options, Some(peak)).0.end, expected.end);
                assert_eq!(run(options, Some(peak - 1)).0.end, SearchEnd::Stopped(Stop::MemoryBudget));
            }
        }
    }
}

#[test]
fn bounded_rebuild_rolls_back_successes_that_the_checker_never_visits() {
    use crate::bounded_check;
    use crate::bounded_rebuild::rebuild;
    use crate::resources::Memory;

    // The first reply lets A1 check D3 successfully, then A1 can also win
    // outright. The second reply reaches D3 by A2 and still needs D3's reply
    // in the certificate: the checker never sees the failed first defence.
    let graph = Tiny(&[
        (Defend, &[(1, To(1)), (2, To(2))]),
        (Attack, &[(3, To(3)), (4, Win)]),
        (Attack, &[(3, To(3))]),
        (Defend, &[(5, Safe)]),
    ]);
    let result = rebuild(&graph, Outcome::Ongoing(entry()), 3, |_| Some(1),
        &mut Visits::new(20), &mut Memory::new(None, 0)).unwrap();
    assert_eq!(result, Some(vec![2, 5]));
    let mut replies = result.unwrap().into_iter();
    let verified = bounded_check::verify::<_, Rejection>(
        &graph, Outcome::Ongoing(entry()), 0, 1, 3, &mut Visits::new(20), 0,
        |_, _| Ok(replies.next()),
    ).unwrap();
    assert_eq!(verified.replies, 2);
    assert_eq!(replies.next(), None);
}

#[test]
fn bounded_rebuild_does_not_revisit_a_failed_horizon_after_a_join() {
    use crate::bounded_rebuild::rebuild;
    use crate::resources::Memory;

    // The first two replies lose to the same immediate check from A1.
    // Four visits suffice only if the second arrival reuses A1's failure.
    let graph = Tiny(&[(Defend, &[(1, To(1)), (2, To(1)), (3, Safe)]), (Attack, &[(4, Win)])]);
    let mut visits = Visits::new(4);
    let result = rebuild(&graph, Outcome::Ongoing(entry()), 2, |_| None, &mut visits, &mut Memory::new(None, 0));
    assert_eq!(result, Ok(Some(vec![3])));
    assert_eq!(visits.search, 4);
}

#[test]
fn certificate_all_parser_rejects_prefix_and_non_exit_sharing() {
    for (exit, sharing) in [("prefix", "exits"), ("timed", "off"), ("timed", "count")] {
        let flags = ["--cert-dir", "certs", "--exit", exit, "--sharing", sharing].map(std::ffi::OsString::from);
        let reason = match crate::parse_options(&flags) {
            Ok(_) => panic!("accepted {exit}/{sharing} for certificates"),
            Err(error) => error,
        };
        assert_eq!(reason.to_string(), "certificate generation requires --exit timed and --sharing exits");

        // These are still valid ordinary search settings without certificates.
        assert!(crate::parse_options(&flags[2..]).is_ok());
    }
}

fn entry() -> State<Tiny> {
    State {
        key: 0,
        grace: None,
    }
}

fn branch(
    before: &State<Tiny>,
    exit: impl Fn(&usize) -> Option<Ply>,
) -> Branch<'_, Tiny, impl Fn(&usize) -> Option<Ply>> {
    Branch {
        before,
        departure: 0,
        ply: 1,
        exit,
    }
}

fn inspect(
    graph: &Tiny,
    replies: &[(usize, u8)],
    exit: impl Fn(&usize) -> Option<Ply>,
    claim: Claim,
) -> Result<(), Rejection> {
    Verifier::default()
        .check(
            graph,
            &branch(&entry(), exit),
            |key| {
                replies
                    .iter()
                    .find(|&&(id, _)| id == *key)
                    .map(|&(_, mv)| mv)
            },
            claim,
            20,
            &mut Visits::new(100),
        )
        .result
}

#[test]
fn memory_budget_checks_exact_boundary_and_overflow() {
    use crate::resources::fits;

    assert!(fits(6, 4, 10), "an exact fit must be permitted");
    assert!(!fits(6, 5, 10), "one excess byte must be rejected");
    assert!(!fits(usize::MAX, 1, usize::MAX), "overflow must be rejected");
}

#[test]
fn generators_stop_before_allocating_a_vertex_over_budget() {
    let graph = Tiny(&[(Attack, &[(0, To(1))]), (Defend, &[(1, Safe)])]);
    let before = entry();
    let visits = || Visits::new(100).with_memory_budget(Some(1), 0);
    let retro = retro::generate(
        &graph,
        &branch(&before, |_| None),
        |_, _, _| {},
        Options::default(),
        None,
        20,
        &mut visits(),
    );
    let pn = pn::generate(
        &graph,
        &Branch {
            before: &before,
            departure: 0,
            ply: 1,
            exit: |_: &usize| None,
        },
        |_, _, _| {},
        pn::Guide {
            hints: None,
            reply_candidates: None,
        },
        Options::default(),
        20,
        &mut visits(),
    );
    for result in [retro, pn] {
        assert_eq!(result.end, SearchEnd::Stopped(Stop::MemoryBudget));
        assert_eq!(result.stats.resources.vertices_capacity, 0);
    }
}

#[test]
fn vector_growth_counts_the_entire_new_region_against_the_budget() {
    use crate::resources::Memory;

    // Four u64s become eight: old 32 B + new 64 B, with another 17 B live.
    for (budget, expected, capacity) in [(113, Ok(()), 8), (112, Err(Stop::MemoryBudget), 4)] {
        let mut values = Vec::with_capacity(4);
        values.extend([1_u64, 2, 3, 4]);
        assert_eq!(
            Memory::new(Some(budget), 49).reserve_vec(&mut values, 1),
            expected,
        );
        assert_eq!(values.capacity(), capacity);
    }
}

#[test]
fn hash_table_growth_counts_the_entire_new_region_against_the_budget() {
    use crate::resources::Memory;
    use std::collections::HashMap;

    // Four buckets become eight. A (u64, u64) and control byte per bucket,
    // plus 16 control bytes per table, cost 84 B and 152 B. Another 17 B is live.
    for (budget, expected, capacity) in [(253, Ok(()), 7), (252, Err(Stop::MemoryBudget), 3)] {
        let mut values = HashMap::with_capacity(3);
        values.extend([(0_u64, 1_u64), (1, 2), (2, 3)]);
        assert_eq!(
            Memory::new(Some(budget), 101).reserve_map(&mut values, 1),
            expected,
        );
        assert_eq!(values.capacity(), capacity);
    }
}

#[test]
fn ordinary_and_trial_checks_stop_mid_graph_without_publishing() {
    let graph = Tiny(&[
        (Attack, &[(0, To(1))]),
        (Defend, &[(1, To(2))]),
        (Attack, &[(2, Safe)]),
    ]);
    let before = entry();
    let branch = branch(&before, |_| None);
    let mut verifier = Verifier::new(Sharing::Exits);
    let mut hints = Hints::new();
    let reply = |key: &usize| (*key == 1).then_some(1);
    let reply_bytes = 73;
    // Allow one pending array, one seen table and one Rc<usize>, but not a second key.
    let sizes = crate::verify::sizes::<Tiny>();
    let one_key = 4 * sizes["pending"].as_u64().unwrap() as usize
        + 4 * (sizes["seen_entry"].as_u64().unwrap() as usize + 1)
        + 16
        + 3 * size_of::<usize>();
    let visits = || Visits::new(100).with_memory_budget(Some(reply_bytes + one_key), 0);
    let checked = generation_check::check(
        &mut verifier, &graph, &branch, reply, Claim::Closed, 20, &mut visits(),
        Candidate { hints: HintUse::Collect(&mut hints), reply_bytes, ..Candidate::default() },
    );
    let trial = generation_check::check(
        &mut verifier, &graph, &branch, reply, Claim::Closed, 20, &mut visits(),
        Candidate { hints: HintUse::Read(&hints), reply_bytes, trial: true, ..Candidate::default() },
    );
    for result in [checked, trial] {
        assert_eq!(result.result, Err(Rejection::Stopped(Stop::MemoryBudget)));
        assert_eq!(result.stats.vertices, 1);
        assert_eq!(result.stats.edges, 1);
        assert_eq!(result.stats.resources.peak_bytes, reply_bytes + one_key);
    }
    assert_eq!(verifier.earliest_exit(&1, 1), None);
    assert_eq!(verifier.distinct(), 0);
    assert_eq!(hints.first(0, &[1]), None);
}

#[test]
fn registering_a_checked_key_does_not_count_the_transferred_allocation_twice() {
    let graph = Tiny(&[(Attack, &[(0, To(1))]), (Defend, &[(1, Safe)])]);
    let before = entry();
    let sizes = crate::verify::sizes::<Tiny>();
    // One queue of four entries, two four-bucket tables and the first
    // allocation of four certificate summaries coexist at registration.
    // The single position key moves between the tables without reallocating.
    let budget = 4 * sizes["pending"].as_u64().unwrap() as usize
        + 4 * (sizes["seen_entry"].as_u64().unwrap() as usize + 1) + 16
        + 4 * (sizes["shared_entry"].as_u64().unwrap() as usize + 1) + 16
        + 4 * sizes["line_reach_entry"].as_u64().unwrap() as usize
        + 3 * size_of::<usize>();
    let mut verifier = Verifier::new(Sharing::Exits);
    let branch = branch(&before, |_| None);
    let mut short = Visits::new(100).with_memory_budget(Some(budget - 1), 0);
    let rejected = verifier.check(&graph, &branch, |_| Some(1), Claim::Closed, 20, &mut short);
    assert_eq!(rejected.result, Err(Rejection::Stopped(Stop::MemoryBudget)));
    assert_eq!(verifier.earliest_exit(&1, 1), None);
    let mut visits = Visits::new(100).with_memory_budget(Some(budget), 0);
    let checked = verifier.check(&graph, &branch, |_| Some(1), Claim::Closed, 20, &mut visits);
    assert_eq!(checked.result, Ok(()));
    assert_eq!(verifier.earliest_exit(&1, 1), Some(0));
}

#[test]
fn opened_edges_include_a_join_an_exit_and_a_terminal() {
    let graph = Tiny(&[
        (Attack, &[(0, To(1))]),
        (Defend, &[(1, To(2))]),
        (Attack, &[(2, To(1)), (3, To(3)), (4, Safe)]),
        (Defend, &[]),
    ]);
    let exit = |key: &usize| (*key == 3).then_some(0);
    let before = entry();
    let retro = retro::generate(
        &graph, &branch(&before, exit), |_, _, _| {}, Options::default(), None, 20,
        &mut Visits::new(100),
    );
    let pn = pn_candidate(&graph, exit, false, 100);
    for result in [retro, pn] {
        assert_eq!(result.end, SearchEnd::Closed);
        // D1's reply creates A2. A2's three checks join D1, exit and end the game.
        assert_eq!(result.stats.resources.opened_edges, 4);
    }
}

#[test]
fn closed_cycle_needs_no_terminal_leaf() {
    // The departing check reaches D1, whose reply reaches A2. Its only check returns to D1.
    let graph = Tiny(&[
        (Attack, &[(0, To(1))]),
        (Defend, &[(1, To(2))]),
        (Attack, &[(2, To(1))]),
    ]);
    let result = retro::generate(
        &graph,
        &branch(&entry(), |_| None),
        |_, _, _| {},
        Options::default(),
        None,
        20,
        &mut Visits::new(100),
    );
    assert_eq!(result.end, SearchEnd::Closed);
    assert_eq!(result.replies.get(&1), Some(&1));
    assert_eq!(inspect(&graph, &[(1, 1)], |_| None, Claim::Closed), Ok(()));
}

#[test]
fn an_attacker_win_leaving_the_cycle_propagates_to_the_entrance() {
    let graph = Tiny(&[
        (Attack, &[(0, To(1))]),
        (Defend, &[(1, To(2))]),
        (Attack, &[(2, To(1)), (3, Win)]),
    ]);
    let result = retro::generate(
        &graph,
        &branch(&entry(), |_| None),
        |_, _, _| {},
        Options::default(),
        None,
        20,
        &mut Visits::new(100),
    );
    assert_eq!(result.end, SearchEnd::AttackerWin);
    assert_eq!(
        inspect(&graph, &[(1, 1)], |_| None, Claim::Closed),
        Err(Rejection::AttackerWin { ply: 3 })
    );
}

#[test]
fn proof_numbers_close_a_cycle_with_no_terminal_leaf() {
    let graph = Tiny(&[
        (Attack, &[(0, To(1))]),
        (Defend, &[(1, To(2))]),
        (Attack, &[(2, To(1))]),
    ]);
    let candidate = pn_candidate(&graph, |_| None, false, 100);
    assert_eq!(candidate.end, SearchEnd::Closed);
    assert_eq!(
        inspect(
            &graph,
            &[(1, *candidate.replies.get(&1).expect("defending reply"))],
            |_| None,
            Claim::Closed
        ),
        Ok(())
    );
}

#[test]
fn proof_numbers_do_not_close_a_cycle_with_an_unanswered_check() {
    let graph = Tiny(&[
        (Attack, &[(0, To(1))]),
        (Defend, &[(1, To(2))]),
        (Attack, &[(2, To(1)), (3, Win)]),
    ]);
    let candidate = pn_candidate(&graph, |_| None, false, 100);
    assert_eq!(candidate.end, SearchEnd::AttackerWin);
}

#[test]
fn proof_numbers_reaches_a_forced_win_when_counts_grow_around_a_cycle() {
    // Two replies at D1 lead to A2 and A4, both of which can win at once.
    // Their first checks instead enter a cycle through D3. A third reply loses
    // immediately. None of the cycle edges can make the immediate wins disappear.
    let graph = Tiny(&[
        (Attack, &[(0, To(1))]),
        (Defend, &[(1, Win), (2, To(4)), (3, To(2))]),
        (Attack, &[(4, To(3)), (5, Safe), (6, Win)]),
        (Defend, &[(7, To(2))]),
        (Attack, &[(8, To(3)), (9, Win)]),
    ]);
    let candidate = pn_candidate(&graph, |_| None, false, 150);
    assert_eq!(candidate.end, SearchEnd::AttackerWin);
}

#[test]
fn proof_numbers_accepts_a_line_exit_reached_at_its_required_time() {
    let graph = Tiny(&[
        (Attack, &[(0, To(1))]),
        (Defend, &[(1, To(2))]),
        (Attack, &[(2, To(3))]),
        (Defend, &[(3, Win)]),
    ]);
    let timed = |key: &usize| (*key == 3).then_some(3);
    let candidate = pn_candidate(&graph, timed, false, 150);
    assert_eq!(candidate.end, SearchEnd::Closed);
    assert_eq!(inspect(&graph, &[(1, 1)], timed, Claim::Closed), Ok(()));
}

#[test]
fn proof_numbers_reopens_a_timed_exit_reached_by_a_shorter_check() {
    // The first check reaches D5 on ply 5; the second reaches it on ply 3.
    // The defender's reply at D5 loses and cannot be skipped on the short arm.
    let graph = Tiny(&[
        (Attack, &[(0, To(1))]),
        (Defend, &[(1, To(2))]),
        (Attack, &[(2, To(3)), (3, To(5))]),
        (Defend, &[(4, To(4))]),
        (Attack, &[(5, To(5))]),
        (Defend, &[(6, Win)]),
    ]);
    let timed = |key: &usize| (*key == 5).then_some(5);
    let candidate = pn_candidate(&graph, timed, false, 150);
    assert_eq!(candidate.end, SearchEnd::AttackerWin);
}

fn pn_branch(
    before: &State<Tiny>,
    exit: impl Fn(&usize) -> Option<Ply>,
    early_loses: bool,
) -> Branch<'_, Tiny, impl Fn(&usize) -> Option<pn::Exit>> {
    Branch {
        before,
        departure: 0,
        ply: 1,
        exit: move |key: &usize| {
            exit(key).map(|earliest| pn::Exit {
                earliest,
                early_loses,
            })
        },
    }
}

#[test]
fn usi_line_uses_the_root_turn_and_excludes_the_final_win() {
    let puzzle =
        crate::puzzle::Puzzle::from_usi("11k/8r3/8K3/12/12/12/12/12/12/12/12/12 w - 27\n4b4c")
            .unwrap();
    assert_eq!(puzzle.deadline(), 0);
    assert!(puzzle.departures(&puzzle.board).is_empty());
}

const WHITE_THREE_PLY_LINE: &str = "11k/8r3/12/8K3/12/12/12/12/12/12/2P9/12 w\n4b4c 4d4e 4c4e";

#[test]
fn usi_white_line_enumerates_only_earlier_alternative_checks() {
    let puzzle = crate::puzzle::Puzzle::from_usi(WHITE_THREE_PLY_LINE).unwrap();
    let departures = puzzle.departures(&puzzle.board);
    let capture = crate::puzzle::csv_move("37,39,144,0").unwrap();
    let line_check = crate::puzzle::csv_move("37,38,144,0").unwrap();
    assert!(departures.contains(&(1, capture)));
    assert!(!departures.contains(&(1, line_check)));
    assert!(departures.iter().all(|&(ply, _)| ply == 1));
    assert_eq!(puzzle.deadline(), 2);
}

#[test]
fn usi_white_branch_is_rejected_when_the_attacker_captures_the_king() {
    let puzzle = crate::puzzle::Puzzle::from_usi(WHITE_THREE_PLY_LINE).unwrap();
    let board = &puzzle.board;
    let capture = crate::puzzle::csv_move("37,39,144,0").unwrap();
    let branch = puzzle.branch(board, 1, capture, true).unwrap();
    let checked = Verifier::default().check(
        board,
        &branch,
        |_| None,
        Claim::Through(2),
        20,
        &mut Visits::new(100),
    );
    assert_eq!(checked.result, Err(Rejection::AttackerWin { ply: 1 }));
}

#[test]
fn usi_line_rejects_a_legal_nonchecking_attack_before_a_royal_capture() {
    let input = "11k/8r3/8K3/12/12/12/12/12/12/12/12/12 w\n4b3b 4c3c 3b3c";
    let Err(error) = crate::puzzle::Puzzle::from_usi(input) else {
        panic!("accepted a legal but nonchecking first move");
    };
    assert_eq!(error.to_string(), "line move 1 is not a legal check");
}

#[test]
fn usi_line_rejects_illegal_incomplete_and_post_terminal_moves() {
    let sfen = "11k/8r3/8K3/12/12/12/12/12/12/12/12/12 w";
    for moves in ["", "馬", "4c4b", "1a1b", "4b4c 4c4d"] {
        assert!(
            crate::puzzle::Puzzle::from_usi(&format!("{sfen}\n{moves}")).is_err(),
            "{moves:?}"
        );
    }
}

#[test]
fn finite_retry_negates_an_eventual_win_after_the_deadline() {
    let graph = Tiny(&[
        (Attack, &[(0, To(1))]),
        (Defend, &[(2, To(2))]),
        (Attack, &[(3, Win)]),
    ]);
    let row = solve_row(
        &graph,
        &branch(&entry(), |_| None),
        &mut Verifier::default(),
        &mut Hints::new(),
        crate::Attempt {
            finite_after_win: Some(2),
            visits: 100,
            vertices: 20,
            ..crate::Attempt::default()
        },
        |_, _, _| {},
    );
    assert_eq!(row["result"], "verified");
    assert_eq!(row["reason"], "finite");
    assert_eq!(row["retry_after_graph_win"]["deadline_ply"], 2);
}

#[test]
fn finite_retry_does_not_certify_a_win_on_the_deadline() {
    let graph = Tiny(&[
        (Attack, &[(0, To(1))]),
        (Defend, &[(2, To(2))]),
        (Attack, &[(3, Win)]),
    ]);
    let row = solve_row(
        &graph,
        &branch(&entry(), |_| None),
        &mut Verifier::default(),
        &mut Hints::new(),
        crate::Attempt {
            finite_after_win: Some(3),
            visits: 100,
            vertices: 20,
            ..crate::Attempt::default()
        },
        |_, _, _| {},
    );
    assert_eq!(row["result"], "unresolved");
    assert_eq!(row["reason"], "attacker_wins_in_bounded_graph");
}

#[test]
fn graph_win_and_finite_retry_share_one_visit_limit() {
    let graph = Tiny(&[(Attack, &[(0, Win)])]);
    let row = solve_row(
        &graph,
        &branch(&entry(), |_| None),
        &mut Verifier::default(),
        &mut Hints::new(),
        crate::Attempt {
            finite_after_win: Some(2),
            visits: 1,
            vertices: 20,
            ..crate::Attempt::default()
        },
        |_, _, _| {},
    );
    assert_eq!(row["reason"], "visit_limit");
    assert_eq!(row["visits"]["total"], 1);
}

fn pn_candidate(
    graph: &Tiny,
    exit: impl Fn(&usize) -> Option<Ply>,
    early_loses: bool,
    limit: u64,
) -> retro::Generated<Tiny> {
    pn::generate(
        graph,
        &pn_branch(&entry(), exit, early_loses),
        |_, _, _| {},
        pn::Guide {
            hints: None,
            reply_candidates: None,
        },
        Options::default(),
        20,
        &mut Visits::new(limit),
    )
}

fn pn_order_graph() -> Tiny {
    Tiny(&[
        (Attack, &[(0, To(1))]),
        (Defend, &[(1, To(2)), (2, To(3))]),
        (Attack, &[(3, Safe), (4, Safe)]),
        (Attack, &[]),
    ])
}

fn solve_pn_order(
    graph: &Tiny,
    exit: impl Fn(&usize) -> Option<Ply>,
    options: Options,
    limit: u64,
    hints: &mut Hints<u8>,
) -> serde_json::Value {
    solve_row(
        graph,
        &branch(&entry(), exit),
        &mut Verifier::default(),
        hints,
        crate::Attempt {
            visits: limit,
            vertices: 20,
            options: Options {
                strategy: Strategy::ProofNumbers,
                ..options
            },
            ..crate::Attempt::default()
        },
        |_, _, _| {},
    )
}

#[test]
fn pn_closing_opens_only_the_exit_reply_instead_of_the_first_generated_reply() {
    let graph = pn_order_graph();
    let exit = |key: &usize| (*key == 3).then_some(0);
    let generation = solve_pn_order(&graph, exit, Options::default(), 100, &mut Hints::new());
    let closing = solve_pn_order(
        &graph,
        exit,
        Options {
            pn_reply_order: PnReplyOrder::Closing,
            ..Options::default()
        },
        100,
        &mut Hints::new(),
    );

    // Closing opens only D1's exit; the destination itself is not a vertex.
    assert_eq!(closing["reason"], "closed_with_prefix_exits");
    assert_eq!(closing["vertices"], 1);
    assert_eq!(closing["visits"]["reply_probes_in_generation"], 1);
    assert_eq!(closing["visits"]["reply_order_entries"], 2);
    // Entrance, root, two ranking visits, one opened reply, its backup,
    // one closure entry, and two verifier moves.
    assert_eq!(closing["visits"]["total"], 9);

    // Generation opens A2 before finding the exit. It uses seven search and
    // four propagation visits, then verifies the two moves to the exit.
    assert_eq!(generation["reason"], "closed_with_prefix_exits");
    assert_eq!(generation["vertices"], 2);
    assert_eq!(generation["visits"]["total"], 13);
}

#[test]
fn pn_closing_does_not_open_an_attacker_win_before_a_safe_terminal() {
    let graph = Tiny(&[(Attack, &[(0, To(1))]), (Defend, &[(1, Win), (2, Safe)])]);
    let row = solve_pn_order(
        &graph,
        |_| None,
        Options {
            pn_reply_order: PnReplyOrder::Closing,
            ..Options::default()
        },
        100,
        &mut Hints::new(),
    );
    assert_eq!(row["result"], "verified");
    assert_eq!(row["visits"]["reply_order_entries"], 2);
    assert_eq!(row["visits"]["reply_probes_in_generation"], 1);
}

#[test]
fn pn_closing_opens_an_evasion_with_two_checks_before_a_reply_leaving_royal_capture() {
    let graph = Tiny(&[
        (Attack, &[(0, To(1))]),
        (Defend, &[(NON_EVASION, To(2)), (1, To(3))]),
        (Attack, &[(u8::MAX, Win)]),
        (Attack, &[(2, Safe), (3, Safe)]),
    ]);
    let mut opened = Vec::new();
    let result = pn::generate(
        &graph,
        &pn_branch(&entry(), |_| None, false),
        |_, _, mv| opened.push(mv),
        pn::Guide {
            hints: None,
            reply_candidates: None,
        },
        Options { pn_reply_order: PnReplyOrder::Closing, ..Options::default() },
        20,
        // Entrance, root, two ranking moves, and one opened reply.
        &mut Visits::new(5),
    );
    assert_eq!(result.end, SearchEnd::Stopped(Stop::VisitLimit));
    assert_eq!(opened, [1]);
}

#[test]
fn pn_closing_ranking_stops_before_opening_a_reply_at_the_visit_limit() {
    let row = solve_pn_order(
        &pn_order_graph(),
        |key| (*key == 3).then_some(0),
        Options {
            pn_reply_order: PnReplyOrder::Closing,
            ..Options::default()
        },
        3,
        &mut Hints::new(),
    );
    // The entrance and root use two visits, leaving only one of the two
    // ranking moves affordable. No reply can be opened or checked.
    assert_eq!(row["reason"], "visit_limit");
    assert_eq!(row["stopped_in"], "generation");
    assert_eq!(row["visits"]["generation_entries"], 2);
    assert_eq!(row["visits"]["reply_order_entries"], 1);
    assert_eq!(row["visits"]["reply_probes_in_generation"], 0);
    assert_eq!(row["visits"]["total"], 3);
}

#[test]
fn pn_closing_preserves_the_hint_ahead_of_an_exit() {
    let mut hints = Hints::new();
    hints.add(0, 1).unwrap();
    let row = solve_pn_order(
        &pn_order_graph(),
        |key| (*key == 3).then_some(0),
        Options {
            pn_reply_order: PnReplyOrder::Closing,
            reply_hints: HintMode::Line,
            ..Options::default()
        },
        100,
        &mut hints,
    );
    // Reply 1 opens A2 before the exit is tried as the cheaper continuation.
    assert_eq!(row["reason"], "closed_with_prefix_exits");
    assert_eq!(row["vertices"], 2);
}

#[test]
fn pn_closing_prefers_an_open_vertex_to_a_new_vertex_with_no_checks() {
    let graph = Tiny(&[
        (Attack, &[(0, To(1))]),
        (Defend, &[(1, To(2))]),
        (Attack, &[(2, To(3)), (3, To(4))]),
        (Defend, &[(4, To(5))]),
        (Defend, &[(5, To(6)), (6, To(5))]),
        (Attack, &[]),
        (Attack, &[]),
    ]);
    let row = solve_pn_order(
        &graph,
        |_| None,
        Options {
            pn_reply_order: PnReplyOrder::Closing,
            ..Options::default()
        },
        100,
        &mut Hints::new(),
    );
    // A2's first check reaches D3 and opens A5. D4 can then join A5
    // rather than opening the equally safe but new A6.
    assert_eq!(row["result"], "verified");
    assert_eq!(row["vertices"], 5);
}

#[test]
fn pn_closing_uses_the_first_reply_with_the_fewest_checks() {
    let graph = Tiny(&[
        (Attack, &[(0, To(1))]),
        (Defend, &[(1, To(2)), (3, To(3)), (2, To(4))]),
        (Attack, &[(4, Safe), (5, Safe)]),
        (Attack, &[]),
        (Attack, &[]),
    ]);
    let candidate = pn::generate(
        &graph,
        &pn_branch(&entry(), |_| None, false),
        |_, _, _| {},
        pn::Guide {
            hints: None,
            reply_candidates: None,
        },
        Options {
            pn_reply_order: PnReplyOrder::Closing,
            ..Options::default()
        },
        20,
        &mut Visits::new(100),
    );
    // Both later replies lead to no checks. Reply 3 precedes reply 2 in
    // generation order and must remain first after ranking.
    assert_eq!(candidate.end, SearchEnd::Closed);
    assert_eq!(candidate.replies.get(&1), Some(&3));
    assert_eq!(candidate.stats.reply_probes, 1);
}

#[test]
fn pn_reply_order_validates_the_strategy_after_parsing_all_options() {
    let parse = |args: &[&str]| {
        let args: Vec<_> = args.iter().map(std::ffi::OsString::from).collect();
        crate::parse_options(&args).map(|(campaign, _)| campaign.options.pn_reply_order)
    };
    assert!(
        parse(&["--pn-reply-order", "closing", "--strategy", "pn"]).unwrap()
            == PnReplyOrder::Closing
    );
    assert!(
        parse(&["--pn-reply-order", "generation", "--strategy", "retro"]).unwrap()
            == PnReplyOrder::Generation
    );
    assert!(parse(&["--pn-reply-order", "closing"]).is_err());
    assert!(parse(&["--strategy", "pn", "--pn-reply-order", "evasions"]).is_err());
}

#[test]
fn retry_plies_reject_zero_duplicates_empty_fields_and_nonnumeric_values() {
    for text in ["0", "7,7", "", "1,,2", "x"] {
        let args = ["--retry-visits", "10", "--retry-plies", text].map(std::ffi::OsString::from);
        assert!(crate::parse_options(&args).is_err(), "{text:?}");
    }
}

#[test]
fn retry_plies_require_retry_visits_and_select_every_move_at_a_selected_ply() {
    let missing = ["--retry-plies", "5,1"].map(std::ffi::OsString::from);
    assert!(crate::parse_options(&missing).is_err());
    let args = ["--retry-visits", "10", "--retry-plies", "5,1"].map(std::ffi::OsString::from);
    let (campaign, _) = crate::parse_options(&args).unwrap();
    let mut branches = [(5, 3), (3, 4), (1, 7), (5, 9)];
    branches.sort_by_key(|&(ply, _)| ply);
    let selected: Vec<_> = branches.into_iter().filter(|&(ply, _)| campaign.retries_ply(ply)).collect();
    assert_eq!(selected, [(1, 7), (5, 3), (5, 9)]);
}

#[test]
fn memory_budget_mib_rejects_conversion_overflow() {
    let overflow = ((usize::MAX >> 20) + 1).to_string();
    let args = ["--memory-budget-mib", &overflow].map(std::ffi::OsString::from);
    assert!(crate::parse_options(&args).is_err());
}

#[test]
fn trials_parse_distinct_positive_limits_in_the_requested_order() {
    use crate::TrialKind::{Finite, Graph};

    let args = ["--trials", "finite:3,graph:3,finite:1", "--retry-visits", "10"]
        .map(std::ffi::OsString::from);
    let (campaign, remaining) = crate::parse_options(&args).unwrap();
    assert!(remaining.is_empty());
    assert_eq!(
        campaign
            .trials
            .iter()
            .map(|trial| (trial.kind, trial.visits.get()))
            .collect::<Vec<_>>(),
        [(Finite, 3), (Graph, 3), (Finite, 1)]
    );
}

#[test]
fn trials_reject_malformed_or_repeated_pairs_and_require_retry_visits() {
    for value in [
        "",
        "graph",
        "graph:",
        "graph:0",
        "graph:-1",
        "graph:18446744073709551616",
        "graph:１",
        "unknown:1",
        "graph:1,",
        "graph:1,graph:01",
    ] {
        let args = ["--retry-visits", "10", "--trials", value].map(std::ffi::OsString::from);
        assert!(crate::parse_options(&args).is_err(), "{value:?}");
    }
    let args = ["--trials", "graph:1"].map(std::ffi::OsString::from);
    assert!(crate::parse_options(&args).is_err());
}

#[test]
fn verified_trial_preserves_shared_exits_and_reply_preferences_across_runs() {
    let graph = Tiny(&[
        (Attack, &[(0, To(1))]),
        (Defend, &[(7, Safe)]),
        (Attack, &[(0, To(3))]),
        (Defend, &[(2, Safe)]),
    ]);
    let mut verifier = Verifier::new(Sharing::Exits);
    let mut hints = Hints::new();
    let attempt = crate::Attempt {
        visits: 100,
        vertices: 20,
        options: Options {
            strategy: Strategy::ProofNumbers,
            reply_hints: HintMode::Checked,
            ..Options::default()
        },
        ..crate::Attempt::default()
    };
    let checked = solve_row(
        &graph,
        &branch(&entry(), |_| None),
        &mut verifier,
        &mut hints,
        attempt,
        |_, _, _| {},
    );
    assert_eq!(checked["result"], "verified");
    let exits = |verifier: &Verifier<usize>| {
        (0..4)
            .filter_map(|key| verifier.earliest_exit(&key, 1).map(|ply| (key, ply)))
            .collect::<Vec<_>>()
    };
    let reply = |hints: &Hints<u8>| hints.first(0, &[2, 7]);
    let after_sweep = (exits(&verifier), reply(&hints));
    assert_eq!(after_sweep, (vec![(1, 0)], Some(1)));

    let before = State { key: 2, grace: None };
    let trial = branch(&before, |_| None);
    let mut observations = Vec::new();
    for _ in 0..2 {
        let row = solve_row(
            &graph,
            &trial,
            &mut verifier,
            &mut hints,
            crate::Attempt {
                trial: true,
                ..attempt
            },
            |_, _, _| {},
        );
        assert_eq!(row["result"], "verified");
        assert_eq!((exits(&verifier), reply(&hints)), after_sweep);
        observations.push((
            row["reason"].clone(),
            row["visits"].clone(),
            row["vertices"].clone(),
        ));
    }
    assert_eq!(observations[0], observations[1]);
}

#[test]
fn checked_reply_for_the_same_check_can_close_a_different_position_within_budget() {
    let graph = Tiny(&[
        (Attack, &[(0, To(1))]),
        (Defend, &[(2, Safe)]),
        (Attack, &[(0, To(3))]),
        (Defend, &[(1, To(4)), (2, Safe)]),
        (Attack, &[(3, To(5)), (4, To(5))]),
        (Defend, &[(5, Safe)]),
    ]);
    let mut hints = Hints::new();
    let mut verifier = Verifier::default();
    let attempt = crate::Attempt {
        deadline: None,
        visits: 100,
        vertices: 20,
        options: Options {
            strategy: Strategy::ProofNumbers,
            reply_hints: HintMode::Checked,
            ..Options::default()
        },
        early_arrivals: crate::EarlyArrivals::Expand,
        ..crate::Attempt::default()
    };
    let taught = solve_row(
        &graph,
        &branch(&entry(), |_| None),
        &mut verifier,
        &mut hints,
        attempt,
        |_, _, _| {},
    );
    assert_eq!(taught["result"], "verified");
    let row = solve_row(
        &graph,
        &branch(
            &State {
                key: 2,
                grace: None,
            },
            |_| None,
        ),
        &mut verifier,
        &mut hints,
        crate::Attempt {
            visits: 7,
            ..attempt
        },
        |_, _, _| {},
    );
    assert_eq!(row["result"], "verified");
}

#[test]
fn a_reply_seen_in_an_unfinished_verification_is_not_learned() {
    let graph = Tiny(&[
        (Attack, &[(0, To(1))]),
        (Defend, &[(2, To(2))]),
        (Attack, &[(3, To(3))]),
        (Defend, &[(4, Safe)]),
    ]);
    let mut hints = Hints::new();
    let row = solve_row(
        &graph,
        &branch(&entry(), |_| None),
        &mut Verifier::default(),
        &mut hints,
        crate::Attempt {
            deadline: None,
            visits: 18,
            vertices: 20,
            options: Options {
                strategy: Strategy::ProofNumbers,
                reply_hints: HintMode::Checked,
                ..Options::default()
            },
            early_arrivals: crate::EarlyArrivals::Expand,
            ..crate::Attempt::default()
        },
        |_, _, _| {},
    );
    assert_eq!(row["stopped_in"], "verification");
    assert_eq!(hints.first(0, &[2]), None);
}

#[test]
fn a_hinted_reply_does_not_exclude_an_unhinted_escape() {
    let graph = Tiny(&[(Attack, &[(0, To(1))]), (Defend, &[(1, Safe), (2, Win)])]);
    let mut hints = Hints::new();
    hints.add(0, 3).unwrap(); // Not legal here.
    hints.add(0, 2).unwrap();
    let result = pn::generate(
        &graph,
        &pn_branch(&entry(), |_| None, false),
        |_, _, _| {},
        pn::Guide {
            hints: Some(&hints),
            reply_candidates: None,
        },
        Options::default(),
        20,
        &mut Visits::new(100),
    );
    assert_eq!(result.end, SearchEnd::Closed);
    assert_eq!(result.replies.get(&1), Some(&1));
}

#[test]
fn a_closure_sweep_after_stagnation_can_certify_a_cycle_before_the_visit_limit() {
    let graph = Tiny(&[
        (Attack, &[(0, To(1))]),
        (Defend, &[(1, To(2)), (2, To(6))]),
        (Attack, &[(1, To(3)), (2, To(5))]),
        (Defend, &[(1, To(4))]),
        (Attack, &[(1, To(8))]),
        (Defend, &[(1, To(6))]),
        (Attack, &[(2, To(3)), (3, To(5)), (4, To(5))]),
        (Attack, &[(1, To(3)), (2, To(5))]),
        (Defend, &[(1, Safe), (2, To(7)), (3, To(7)), (4, To(6))]),
    ]);
    let row = solve_row(
        &graph,
        &branch(&entry(), |_| None),
        &mut Verifier::default(),
        &mut Hints::new(),
        crate::Attempt {
            deadline: None,
            visits: 145,
            vertices: 20,
            options: Options {
                strategy: Strategy::ProofNumbers,
                pn_stall: PnStall::Sweep,
                ..Options::default()
            },
            early_arrivals: crate::EarlyArrivals::Expand,
            ..crate::Attempt::default()
        },
        |_, _, _| {},
    );
    assert_eq!(row["result"], "verified");
}

#[test]
fn weak_proof_numbers_do_not_drop_an_attack_outside_the_shared_cycle() {
    let graph = Tiny(&[
        (Attack, &[(0, To(1))]),
        (Defend, &[(1, To(2))]),
        (Attack, &[(2, To(3)), (3, To(3)), (4, To(4))]),
        (Defend, &[(5, To(2))]),
        (Defend, &[(6, Win)]),
    ]);
    let candidate = pn::generate(
        &graph,
        &pn_branch(&entry(), |_| None, false),
        |_, _, _| {},
        pn::Guide {
            hints: None,
            reply_candidates: None,
        },
        Options {
            pn_numbers: PnNumbers::Weak,
            ..Options::default()
        },
        20,
        &mut Visits::new(100),
    );
    assert_eq!(candidate.end, SearchEnd::AttackerWin);
}

#[test]
fn proof_numbers_choose_a_reply_that_avoids_an_early_arrival() {
    let graph = Tiny(&[
        (Attack, &[(0, To(1))]),
        (Defend, &[(1, To(2)), (2, Safe)]),
        (Attack, &[]),
    ]);
    let candidate = pn_candidate(&graph, |key| (*key == 2).then_some(4), true, 300);
    assert_eq!(candidate.end, SearchEnd::Closed);
    assert_eq!(candidate.replies.get(&1), Some(&2));
}

#[test]
fn proof_numbers_distinguish_an_unavoidable_early_arrival_from_mate() {
    let graph = Tiny(&[
        (Attack, &[(0, To(1))]),
        (Defend, &[(1, To(2))]),
        (Attack, &[]),
    ]);
    let candidate = pn_candidate(&graph, |key| (*key == 2).then_some(4), true, 300);
    assert_eq!(candidate.end, SearchEnd::AttackerWinWithEarlyArrival);
}

#[test]
fn checker_rejects_the_missing_reply_at_an_early_line_arrival() {
    let graph = Tiny(&[
        (Attack, &[(0, To(1))]),
        (Defend, &[(1, To(2))]),
        (Attack, &[(2, To(3))]),
        (Defend, &[(3, Safe)]),
    ]);
    let on_time = |key: &usize| (*key == 3).then_some(3);
    let early = |key: &usize| (*key == 3).then_some(5);
    assert_eq!(inspect(&graph, &[(1, 1)], on_time, Claim::Closed), Ok(()));
    assert_eq!(
        inspect(&graph, &[(1, 1)], early, Claim::Closed),
        Err(Rejection::MissingReply { ply: 3 })
    );
}

#[test]
fn early_arrival_search_uses_the_shorter_of_all_attacker_routes() {
    // Both checks reach D5, and the longer route alone would allow the exit.
    let graph = Tiny(&[
        (Attack, &[(0, To(1))]),
        (Defend, &[(1, To(2))]),
        (Attack, &[(2, To(3)), (3, To(5))]),
        (Defend, &[(4, To(4))]),
        (Attack, &[(5, To(5))]),
        (Defend, &[(6, Safe)]),
    ]);
    let candidate = pn_candidate(&graph, |key| (*key == 5).then_some(5), true, 300);
    assert_eq!(candidate.end, SearchEnd::AttackerWinWithEarlyArrival);
}

#[test]
fn early_arrival_search_can_replace_the_short_reply_with_an_on_time_route() {
    // Both replies reach A5. Only the second one reaches D6 at or after ply 7.
    let graph = Tiny(&[
        (Attack, &[(0, To(1))]),
        (Defend, &[(1, To(2)), (2, To(3))]),
        (Attack, &[(3, To(4))]),
        (Attack, &[(4, To(7))]),
        (Defend, &[(5, To(5))]),
        (Attack, &[(6, To(6))]),
        (Defend, &[(7, Safe)]),
        (Defend, &[(8, To(8))]),
        (Attack, &[(9, To(9))]),
        (Defend, &[(10, To(5))]),
    ]);
    let exit = |key: &usize| (*key == 6).then_some(7);
    let candidate = pn_candidate(&graph, exit, true, 300);
    assert_eq!(candidate.end, SearchEnd::Closed);
    assert_eq!(candidate.replies.get(&1), Some(&2));
    assert_eq!(
        Verifier::default()
            .check(
                &graph,
                &branch(&entry(), exit),
                |key| candidate.replies.get(key).copied(),
                Claim::Closed,
                20,
                &mut Visits::new(100),
            )
            .result,
        Ok(())
    );
}

#[test]
fn branch_with_unavoidable_early_arrival_retries_without_the_approximation() {
    let graph = Tiny(&[
        (Attack, &[(0, To(1))]),
        (Defend, &[(1, To(2))]),
        (Attack, &[]),
    ]);
    let row = solve_row(
        &graph,
        &branch(&entry(), |key| (*key == 2).then_some(4)),
        &mut Verifier::default(),
        &mut Hints::new(),
        crate::Attempt {
            deadline: None,
            visits: 100,
            vertices: 20,
            options: Options {
                strategy: Strategy::ProofNumbers,
                exit: ExitMode::Timed,
                ..Options::default()
            },
            early_arrivals: crate::EarlyArrivals::Line,
            ..crate::Attempt::default()
        },
        |_, _, _| {},
    );
    assert_eq!(
        row["retry_after_early_arrival"]["reason"],
        "attacker_wins_with_early_arrival"
    );
    assert_eq!(row["result"], "verified");
    assert_eq!(row["reason"], "closed");
}

#[test]
fn proof_numbers_try_a_deferred_reply_if_all_evasions_lose() {
    let graph = Tiny(&[
        (Attack, &[(0, To(1))]),
        (Defend, &[(1, Win), (NON_EVASION, Safe)]),
    ]);
    let run = |regenerate_replies| {
        let mut visits = Visits::new(100);
        let mut opened = Vec::new();
        let candidate = pn::generate(
            &graph,
            &pn_branch(&entry(), |_| None, false),
            |_, _, mv| opened.push(mv),
            pn::Guide { hints: None, reply_candidates: None },
            Options { regenerate_replies, ..Options::default() },
            20,
            &mut visits,
        );
        (candidate, (visits.search, visits.propagation, visits.probe), opened)
    };
    let (stored, stored_visits, stored_opened) = run(false);
    let (candidate, visits, opened) = run(true);
    assert_eq!(stored.end, SearchEnd::Closed);
    assert_eq!(candidate.end, stored.end);
    assert_eq!(candidate.replies.get(&1), Some(&NON_EVASION));
    assert_eq!(candidate.replies, stored.replies);
    assert_eq!(candidate.stats.vertices, stored.stats.vertices);
    assert_eq!(visits, stored_visits);
    assert_eq!(stored_opened, [1, NON_EVASION]);
    assert_eq!(opened, stored_opened);
}

#[test]
fn propagation_replaces_a_losing_reply_with_an_escape() {
    let graph = Tiny(&[
        (Attack, &[(0, To(1))]),
        (Defend, &[(1, To(2)), (2, Safe)]),
        (Attack, &[(3, Win)]),
    ]);
    let mut visits = Visits::new(100);
    let result = retro::generate(
        &graph,
        &branch(&entry(), |_| None),
        |_, _, _| {},
        Options::default(),
        None,
        20,
        &mut visits,
    );
    assert_eq!(result.end, SearchEnd::Closed);
    assert_eq!(result.replies.get(&1), Some(&2));
    assert_eq!(result.stats.reply_changes, 1);
    assert_eq!(visits.propagation, 1);
}

#[test]
fn checker_expands_every_check_and_rejects_an_omitted_reply() {
    // Omitting only the response needed by the second check must not hide that check.
    let graph = Tiny(&[
        (Attack, &[(0, To(1))]),
        (Defend, &[(1, To(2))]),
        (Attack, &[(2, To(3)), (3, To(4))]),
        (Defend, &[(4, Safe)]),
        (Defend, &[(5, Safe)]),
    ]);
    assert_eq!(
        inspect(&graph, &[(1, 1), (3, 4), (4, 5)], |_| None, Claim::Closed),
        Ok(())
    );
    assert_eq!(
        inspect(&graph, &[(1, 1), (3, 4)], |_| None, Claim::Closed),
        Err(Rejection::MissingReply { ply: 3 })
    );
}

// The first certificate proves D1 by a legal reply to a safe terminal.
// Another branch reaches the same D1 but carries no reply of its own.
fn check_shared_exit(
    proved_at: Ply,
    claim: Claim,
    first_reply: Option<u8>,
    arrival_branch: Ply,
) -> Result<(), Rejection> {
    let graph = Tiny(&[(Attack, &[(0, To(1))]), (Defend, &[(1, Safe)])]);
    let before = entry();
    let departure = |ply| Branch {
        before: &before,
        departure: 0,
        ply,
        exit: |_: &usize| None,
    };
    let mut verifier = Verifier::new(Sharing::Exits);
    let prior = verifier.check(
        &graph,
        &departure(proved_at),
        |_| first_reply,
        claim,
        20,
        &mut Visits::new(100),
    );
    assert_eq!(
        prior.result,
        if first_reply.is_some() || matches!(claim, Claim::Through(_)) {
            Ok(())
        } else {
            Err(Rejection::MissingReply { ply: proved_at })
        }
    );
    verifier
        .check(
            &graph,
            &departure(arrival_branch),
            |_| None,
            Claim::Closed,
            20,
            &mut Visits::new(100),
        )
        .result
}

#[test]
fn checker_accepts_shared_exits_verified_at_the_same_or_earlier_departure() {
    for proved_at in [1, 3] {
        assert_eq!(
            check_shared_exit(proved_at, Claim::Closed, Some(1), 3),
            Ok(())
        );
    }
}

#[test]
fn checker_accepts_a_later_witness_with_no_arrival_condition_or_line_exit() {
    assert_eq!(check_shared_exit(5, Claim::Closed, Some(1), 3), Ok(()));
}

#[test]
fn checker_rejects_shared_exits_of_a_rejected_certificate() {
    assert_eq!(
        check_shared_exit(1, Claim::Closed, None, 3),
        Err(Rejection::MissingReply { ply: 3 })
    );
}

#[test]
fn checker_does_not_share_vertices_from_a_finite_certificate() {
    assert_eq!(
        check_shared_exit(1, Claim::Through(2), Some(1), 3),
        Err(Rejection::MissingReply { ply: 3 })
    );
}

fn timed_share_fixture() -> Tiny {
    Tiny(&[
        (Attack, &[(0, To(1))]),
        (Defend, &[(1, To(2))]),
        (Attack, &[(2, To(3))]),
        (Defend, &[(3, To(4))]),
        (Attack, &[(4, To(5))]),
        (Defend, &[(5, Win)]),
        (Attack, &[(0, To(3))]),
        (Attack, &[(0, To(8))]),
        (Defend, &[(8, To(9))]),
        (Attack, &[(9, To(10))]),
        (Defend, &[(10, To(11))]),
        (Attack, &[(11, To(3))]),
        (Attack, &[(0, To(10))]),
        (Attack, &[(0, To(14))]),
        (Defend, &[(14, To(15))]),
        (Attack, &[(15, To(16))]),
        (Defend, &[(16, To(17))]),
        (Attack, &[(17, To(3))]),
    ])
}

fn check_in_session(
    verifier: &mut Verifier<usize>,
    before: usize,
    ply: Ply,
    exit_at: Option<Ply>,
    replies: &[(usize, u8)],
) -> Result<(), Rejection> {
    verifier
        .check(
            &timed_share_fixture(),
            &Branch {
                before: &State {
                    key: before,
                    grace: None,
                },
                departure: 0,
                ply,
                exit: |key: &usize| if *key == 5 { exit_at } else { None },
            },
            |key| {
                replies
                    .iter()
                    .find(|&(position, _)| position == key)
                    .map(|&(_, mv)| mv)
            },
            Claim::Closed,
            20,
            &mut Visits::new(100),
        )
        .result
}

fn verified_timed_source(exit_at: Ply) -> Verifier<usize> {
    let mut verifier = Verifier::new(Sharing::Exits);
    assert_eq!(
        check_in_session(&mut verifier, 0, 1, Some(exit_at), &[(1, 1), (3, 3)]),
        Ok(())
    );
    verifier
}

#[test]
fn checker_accepts_a_timed_shared_exit_on_time_or_later() {
    let mut verifier = verified_timed_source(5);
    for ply in [3, 5] {
        assert_eq!(check_in_session(&mut verifier, 6, ply, None, &[]), Ok(()));
    }
}

#[test]
fn checker_rejects_a_timed_shared_exit_reached_too_early() {
    let mut verifier = verified_timed_source(5);
    assert_eq!(
        check_in_session(&mut verifier, 6, 2, None, &[]),
        Err(Rejection::MissingReply { ply: 2 })
    );
}

#[test]
fn generation_only_excludes_early_shared_arrival_when_requested() {
    let graph = timed_share_fixture();
    let before = State {
        key: 6,
        grace: None,
    };
    let branch = Branch {
        before: &before,
        departure: 0,
        ply: 2,
        exit: |_: &usize| None,
    };
    let solve = |early_arrivals| {
        solve_row(
            &graph,
            &branch,
            &mut verified_timed_source(5),
            &mut Hints::new(),
            crate::Attempt {
                deadline: None,
                visits: 100,
                vertices: 20,
                options: Options {
                    exit: ExitMode::Timed,
                    strategy: Strategy::ProofNumbers,
                    ..Options::default()
                },
                early_arrivals,
                ..crate::Attempt::default()
            },
            |_, _, _| {},
        )
    };
    let expand = solve(crate::EarlyArrivals::Line);
    assert_eq!(expand["reason"], "attacker_wins_in_graph");
    assert!(expand["retry_after_early_arrival"].is_null());
    let exclude = solve(crate::EarlyArrivals::LineAndShared);
    assert_eq!(exclude["reason"], "attacker_wins_in_graph");
    assert_eq!(
        exclude["retry_after_early_arrival"]["reason"],
        "attacker_wins_with_early_arrival"
    );
}

#[test]
fn checker_allows_an_earlier_arrival_to_shared_vertices_when_only_prefix_exits_were_used() {
    let mut verifier = verified_timed_source(0);
    assert_eq!(check_in_session(&mut verifier, 6, 2, None, &[]), Ok(()));
}

#[test]
fn checker_carries_the_time_constraint_through_a_shared_exit() {
    let mut verifier = verified_timed_source(5);
    assert_eq!(
        check_in_session(&mut verifier, 7, 1, None, &[(8, 8), (10, 10)]),
        Ok(())
    );
    assert_eq!(
        check_in_session(&mut verifier, 12, 2, None, &[]),
        Err(Rejection::MissingReply { ply: 2 })
    );
}

#[test]
fn checker_does_not_combine_the_branch_ply_and_arrival_from_different_proofs() {
    let mut verifier = Verifier::new(Sharing::Exits);
    assert_eq!(
        check_in_session(&mut verifier, 7, 1, Some(5), &[(8, 8), (10, 10), (3, 3)]),
        Ok(())
    );
    assert_eq!(
        check_in_session(&mut verifier, 6, 3, Some(5), &[(3, 3)]),
        Ok(())
    );
    assert_eq!(
        check_in_session(&mut verifier, 0, 1, None, &[(1, 1)]),
        Err(Rejection::MissingReply { ply: 3 })
    );
    assert_eq!(
        check_in_session(&mut verifier, 13, 1, None, &[(14, 14), (16, 16)]),
        Ok(())
    );
}

#[test]
fn checker_rejects_an_illegal_selected_reply() {
    let graph = Tiny(&[(Attack, &[(0, To(1))]), (Defend, &[(1, Safe)])]);
    assert_eq!(
        inspect(&graph, &[(1, 2)], |_| None, Claim::Closed),
        Err(Rejection::IllegalReply { ply: 1 })
    );
}

#[test]
fn win_on_the_deadline_fails_but_a_win_after_the_deadline_does_not() {
    let graph = Tiny(&[
        (Attack, &[(0, To(1))]),
        (Defend, &[(1, To(2))]),
        (Attack, &[(2, Win)]),
    ]);
    let replies = &[(1, 1)];
    assert_eq!(
        inspect(&graph, replies, |_| None, Claim::Through(2)),
        Ok(())
    );
    assert_eq!(
        inspect(&graph, replies, |_| None, Claim::Through(3)),
        Err(Rejection::AttackerWin { ply: 3 })
    );
}

#[test]
fn attacker_win_is_checked_even_on_the_entrance_move() {
    let graph = Tiny(&[(Attack, &[(0, Win)])]);
    assert_eq!(
        inspect(&graph, &[], |_| None, Claim::Through(1)),
        Err(Rejection::AttackerWin { ply: 1 })
    );
}

#[test]
fn checker_expands_a_line_position_reached_too_early() {
    let graph = Tiny(&[
        (Attack, &[(0, To(1))]),
        (Defend, &[(1, To(2))]),
        (Attack, &[(2, Win)]),
    ]);
    let exit = |line_ply| move |key: &usize| (*key == 2).then_some(line_ply);
    assert_eq!(
        inspect(&graph, &[(1, 1)], exit(2), Claim::Through(3)),
        Ok(())
    );
    assert_eq!(
        inspect(&graph, &[(1, 1)], exit(4), Claim::Through(3)),
        Err(Rejection::AttackerWin { ply: 3 })
    );
}

// With a stack, the long arm registers A7 at ply 6 before the short arm
// reaches it at ply 4. D8 is then discovered as a possible exit at ply 7.
fn early_join_graph() -> Tiny {
    Tiny(&[
        (Attack, &[(0, To(1))]),
        (Defend, &[(1, To(2))]),
        (Attack, &[(2, To(3)), (3, To(4))]),
        (Defend, &[(4, To(7))]),
        (Defend, &[(5, To(5))]),
        (Attack, &[(6, To(6))]),
        (Defend, &[(7, To(7))]),
        (Attack, &[(8, To(8))]),
        (Defend, &[(9, Safe)]),
    ])
}

#[test]
fn timed_checker_rejects_a_later_exit_witness_when_a_shorter_route_reaches_it_early() {
    let graph = Tiny(&[
        (Attack, &[(0, To(1))]),
        (Defend, &[(1, To(2))]),
        (Attack, &[(2, To(3)), (3, To(4))]),
        (Defend, &[(4, To(7))]),
        (Defend, &[(5, To(5))]),
        (Attack, &[(6, To(6))]),
        (Defend, &[(7, To(9))]),
        (Attack, &[(8, To(8))]),
        (Defend, &[(9, Safe)]),
        (Attack, &[(10, To(8))]),
    ]);
    let replies = [(1, 1), (3, 4), (4, 5), (6, 7)];
    let find_reply = |key: &usize| {
        replies
            .iter()
            .find(|&&(id, _)| id == *key)
            .map(|&(_, mv)| mv)
    };
    let before = entry();
    let early = Verifier::default().check(
        &graph,
        &branch(&before, |key| (*key == 8).then_some(7)),
        find_reply,
        Claim::Closed,
        20,
        &mut Visits::new(100),
    );
    assert_eq!(early.result, Err(Rejection::MissingReply { ply: 5 }));
    let on_time = Verifier::default().check(
        &graph,
        &branch(&before, |key| (*key == 8).then_some(5)),
        find_reply,
        Claim::Closed,
        20,
        &mut Visits::new(100),
    );
    assert_eq!(on_time.result, Ok(()));
    assert_eq!(on_time.stats.exit_targets.get(&5), Some(&(5, 2)));

    let supplied = Verifier::default().check(
        &graph,
        &branch(&before, |key| (*key == 8).then_some(7)),
        |key| if *key == 8 { Some(9) } else { find_reply(key) },
        Claim::Closed,
        20,
        &mut Visits::new(100),
    );
    assert_eq!(supplied.result, Ok(()));
    assert!(
        supplied.stats.exit_targets.is_empty(),
        "the earlier arrival was expanded"
    );
}

#[test]
fn timed_generation_reopens_an_exit_reached_earlier_through_an_expanded_join() {
    let graph = early_join_graph();
    let before = entry();
    let branch = branch(&before, |key| (*key == 8).then_some(7));
    let mut visits = Visits::new(100);
    let result = retro::generate(
        &graph,
        &branch,
        |_, _, _| {},
        Options {
            exit: ExitMode::Timed,
            frontier: Frontier::Dfs,
            ..Options::default()
        },
        None,
        20,
        &mut visits,
    );
    assert_eq!(result.end, SearchEnd::Closed);
    assert_eq!(result.replies.get(&8), Some(&9));
    let checked = Verifier::default().check(
        &graph,
        &branch,
        |key| result.replies.get(key).copied(),
        Claim::Closed,
        20,
        &mut visits,
    );
    assert_eq!(checked.result, Ok(()));
}

#[test]
fn closing_prefers_the_first_terminal_escape_over_an_unexpanded_leaf() {
    let graph = Tiny(&[
        (Attack, &[(0, To(1))]),
        (Defend, &[(1, To(2)), (2, Safe), (3, Safe)]),
        (Attack, &[]),
    ]);
    let result = retro::generate(
        &graph,
        &branch(&entry(), |_| None),
        |_, _, _| {},
        Options {
            reply_order: ReplyOrder::Closing,
            ..Options::default()
        },
        None,
        20,
        &mut Visits::new(100),
    );
    assert_eq!(result.end, SearchEnd::Closed);
    assert_eq!(result.replies.get(&1), Some(&2));
}

#[test]
fn closing_prefers_an_existing_candidate_to_a_new_one_with_no_checks() {
    let graph = Tiny(&[
        (Attack, &[(0, To(1))]),
        (Defend, &[(1, To(2))]),
        (Attack, &[(2, To(3)), (3, To(4))]),
        (Defend, &[(4, To(7)), (5, To(5))]),
        (Defend, &[(6, To(5))]),
        (Attack, &[(7, To(6))]),
        (Defend, &[(8, Safe)]),
        (Attack, &[]),
    ]);
    let result = retro::generate(
        &graph,
        &branch(&entry(), |_| None),
        |_, _, _| {},
        Options {
            frontier: Frontier::Dfs,
            reply_order: ReplyOrder::Closing,
            ..Options::default()
        },
        None,
        20,
        &mut Visits::new(100),
    );
    assert_eq!(result.end, SearchEnd::Closed);
    assert_eq!(result.replies.get(&3), Some(&5));
}

#[test]
fn closing_prioritizes_avoiding_a_royal_capture_over_a_fewer_checks() {
    let graph = Tiny(&[
        (Attack, &[(0, To(1))]),
        (Defend, &[(1, To(2)), (2, To(3))]),
        (Attack, &[(u8::MAX, Win)]),
        (Attack, &[(3, Safe), (4, Safe)]),
    ]);
    let result = retro::generate(
        &graph,
        &branch(&entry(), |_| None),
        |_, _, _| {},
        Options {
            reply_order: ReplyOrder::Closing,
            ..Options::default()
        },
        None,
        20,
        &mut Visits::new(100),
    );
    assert_eq!(result.end, SearchEnd::Closed);
    assert_eq!(result.replies.get(&1), Some(&2));
    assert_eq!(result.stats.reply_changes, 0);
}

#[test]
fn checker_expands_a_join_with_the_largest_remaining_horizon() {
    // The shorter route reaches A7 on ply 4 and wins on ply 7.
    // A stack visits the longer route first and records A7 on ply 6, hiding the win.
    let graph = Tiny(&[
        (Attack, &[(0, To(1))]),
        (Defend, &[(1, To(2))]),
        (Attack, &[(3, To(6)), (2, To(3))]),
        (Defend, &[(4, To(4))]),
        (Attack, &[(5, To(5))]),
        (Defend, &[(6, To(7))]),
        (Defend, &[(7, To(7))]),
        (Attack, &[(8, To(8))]),
        (Defend, &[(9, To(9))]),
        (Attack, &[(10, Win)]),
    ]);
    let replies = &[(1, 1), (3, 4), (5, 6), (6, 7), (8, 9)];
    assert_eq!(
        inspect(&graph, replies, |_| None, Claim::Through(7)),
        Err(Rejection::AttackerWin { ply: 7 })
    );
}

#[test]
fn bounded_generation_supplies_replies_only_needed_through_the_deadline() {
    let graph = Tiny(&[
        (Attack, &[(0, To(1))]),
        (Defend, &[(1, To(2))]),
        (Attack, &[(2, Win)]),
    ]);
    let before = entry();
    let branch = branch(&before, |_| None);
    let mut visits = Visits::new(10);
    let result = retro::generate(
        &graph,
        &branch,
        |_, _, _| {},
        Options::default(),
        Some(2),
        20,
        &mut visits,
    );
    assert_eq!(result.end, SearchEnd::Closed);
    let reply = |key: &usize| result.replies.get(key).copied();
    let bounded =
        Verifier::default().check(&graph, &branch, reply, Claim::Through(2), 20, &mut visits);
    assert_eq!(bounded.result, Ok(()));
    let closed = Verifier::default().check(&graph, &branch, reply, Claim::Closed, 20, &mut visits);
    assert_eq!(closed.result, Err(Rejection::AttackerWin { ply: 3 }));
}

#[test]
fn an_eventual_mate_can_pass_a_finite_deadline() {
    let graph = Tiny(&[
        (Attack, &[(0, To(1))]),
        (Defend, &[(1, To(2))]),
        (Attack, &[(2, Win)]),
    ]);
    let branch = Branch {
        before: &entry(),
        departure: 0,
        ply: 1,
        exit: |_: &usize| None,
    };
    let attempt = crate::Attempt {
        deadline: None,
        visits: 100,
        vertices: 20,
        options: Options {
            strategy: Strategy::ProofNumbers,
            ..Options::default()
        },
        early_arrivals: crate::EarlyArrivals::Expand,
        ..crate::Attempt::default()
    };
    let solve = |attempt| {
        solve_row(
            &graph,
            &branch,
            &mut Verifier::default(),
            &mut Hints::new(),
            attempt,
            |_, _, _| {},
        )
    };
    assert_eq!(solve(attempt)["reason"], "attacker_wins_in_graph");
    let finite = solve(crate::Attempt {
        deadline: Some(2),
        ..attempt
    });
    assert_eq!(finite["result"], "verified");
    assert_eq!(finite["reason"], "finite");
}

#[test]
fn an_unexpanded_vertex_at_the_capacity_limit_is_not_a_proof() {
    let graph = Tiny(&[
        (Attack, &[(0, To(1))]),
        (Defend, &[(1, To(2))]),
        (Attack, &[]),
    ]);
    let before = entry();
    let branch = branch(&before, |_| None);
    let result = retro::generate(
        &graph,
        &branch,
        |_, _, _| {},
        Options::default(),
        None,
        1,
        &mut Visits::new(10),
    );
    assert_eq!(result.end, SearchEnd::Stopped(Stop::VertexLimit));
    let checked = Verifier::default().check(
        &graph,
        &branch,
        |_| Some(1),
        Claim::Closed,
        1,
        &mut Visits::new(10),
    );
    assert_eq!(checked.result, Err(Rejection::Stopped(Stop::VertexLimit)));
}

#[test]
fn verification_consumes_the_budget_left_after_generation() {
    let graph = Tiny(&[
        (Attack, &[(0, To(1))]),
        (Defend, &[(1, To(2))]),
        (Attack, &[]),
    ]);
    let mut visits = Visits::new(3);
    let result = retro::generate(
        &graph,
        &branch(&entry(), |_| None),
        |_, _, _| {},
        Options::default(),
        None,
        20,
        &mut visits,
    );
    assert_eq!(result.end, SearchEnd::Closed);
    assert_eq!(
        Verifier::default()
            .check(
                &graph,
                &branch(&entry(), |_| None),
                |key| result.replies.get(key).copied(),
                Claim::Closed,
                20,
                &mut visits
            )
            .result,
        Err(Rejection::Stopped(Stop::VisitLimit))
    );
}
