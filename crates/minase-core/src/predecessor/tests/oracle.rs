//! 有限集合内の全順方向辺から直前局面表を作り、逆生成の結果を同じ有限集合に制限して完全一致を検査する。

use super::*;
use crate::RuleOption::*;
use std::collections::HashMap;

/// この有限集合に対する集合Aの独立判定。
fn admissible(rules: MoveRules, p: &Position) -> bool {
    if p.validate().is_err() {
        return false;
    }
    // 第4・5・9条: 王各1枚、先手歩兵由来高々1枚、後手獅子高々1枚。
    // 構成時点でこの枚数に限るため在庫超過はなく、両側の麒麟在庫は必ず欠ける。
    // 第30条: 保留候補は敵陣内の不成歩兵1枚だけ。promotion:zone-with-entry-delayの高々1個も満たす。
    if rules.promotion == PromotionRule::Standard
        && !rules.deferred_pawn_last_rank_only
        && !p.promotion_deferred().is_empty()
    {
        return false;
    }
    // [`predecessor`](crate::predecessor)の集合Aの先獅子条件により、角鷹と飛鷲がないこの有限集合では空升記録を認めない。
    // 麒麟由来の成獅子もないので、記録升は直前着手側の非獅子に限る。
    match p.lion_capture_square() {
        None => true,
        Some(square) => p.piece_at(square).is_some_and(|pc| {
            pc.color() == Some(p.side_to_move().opposite()) && pc.kind() != Some(PieceKind::Lion)
        }),
    }
}

fn states(rules: MoveRules) -> HashSet<Position> {
    // 敵陣境界を含む4升上の配置と一時状態を全列挙する。
    let squares: Vec<_> = (0..=1)
        .flat_map(|file| (7..=8).map(move |rank| sq(file, rank)))
        .collect();
    let mut result = HashSet::new();
    let pawn_choices: Vec<_> = std::iter::once(None)
        .chain(squares.iter().flat_map(|&s| {
            [
                Some((s, piece(Color::Black, PieceKind::Pawn))),
                Some((
                    s,
                    PieceCode::new_promoted(Color::Black, PieceKind::GoldGeneral).unwrap(),
                )),
            ]
        }))
        .collect();
    for &black in &squares {
        for &white in &squares {
            for &pawn in &pawn_choices {
                for lion in std::iter::once(None).chain(squares.iter().copied().map(Some)) {
                    let mut pieces = vec![
                        (black, piece(Color::Black, PieceKind::King)),
                        (white, piece(Color::White, PieceKind::King)),
                    ];
                    pieces.extend(pawn);
                    if let Some(s) = lion {
                        pieces.push((s, piece(Color::White, PieceKind::Lion)));
                    }
                    if pieces.iter().map(|&(s, _)| s).collect::<HashSet<_>>().len() != pieces.len()
                    {
                        continue;
                    }
                    let eligible = pawn.filter(|&(s, pc)| s.rank() >= 8 && !pc.is_promoted());
                    for side in Color::ALL {
                        for deferred in [false, true] {
                            if deferred && eligible.is_none() {
                                continue;
                            }
                            let mut builder = PositionBuilder::new(side);
                            for &(s, pc) in &pieces {
                                builder.put(s, pc).unwrap();
                            }
                            if deferred {
                                builder
                                    .mark_promotion_deferred(eligible.unwrap().0)
                                    .unwrap();
                            }
                            let base = builder.finish().unwrap();
                            for record in
                                std::iter::once(None).chain(squares.iter().copied().map(Some))
                            {
                                let mut p = base.clone();
                                if p.set_lion_capture(record).is_ok() && admissible(rules, &p) {
                                    result.insert(p);
                                }
                            }
                        }
                    }
                }
            }
        }
    }
    result
}

fn compare_oracle(rules: MoveRules) {
    let states = states(rules);
    let forward = MoveGenerator::new(rules);
    let reverse = PredecessorGenerator::new(rules);
    let mut table: HashMap<Position, HashSet<Position>> = HashMap::new();
    let mut moves = Vec::new();
    let mut edges = 0;
    let mut staged = 0;
    let mut promotions = 0;
    for p in &states {
        moves.clear();
        forward.generate_moves(p, &mut moves);
        for &mv in &moves {
            let mut q = p.clone();
            q.try_make_move(mv, &forward).unwrap();
            if states.contains(&q) {
                table.entry(q).or_default().insert(p.clone());
                edges += 1;
                staged += usize::from(mv.mid.is_some());
                promotions += usize::from(mv.promote);
            }
        }
    }
    assert!(edges > 0 && staged > 0 && promotions > 0);
    let unique_edges: usize = table.values().map(HashSet::len).sum();
    println!(
        "predecessor_oracle {rules:?}: |S|={}, edges={edges}, unique_edges={unique_edges}, staged={staged}, promotions={promotions}",
        states.len()
    );
    let empty = HashSet::new();
    for q in &states {
        let actual: HashSet<_> = reverse
            .generate_predecessors(q)
            .unwrap()
            .into_iter()
            .filter(|p| states.contains(p))
            .collect();
        let expected = table.get(q).unwrap_or(&empty);
        assert_eq!(
            &actual,
            expected,
            "oracle mismatch for {}",
            crate::to_sfen(q)
        );
    }
}

/// 標準規則で、逆生成を有限集合に制限した結果が全順方向辺による直前局面表と一致する。
#[test]
#[ignore = "標準規則の有限状態全列挙(約100秒、直前局面の集合が大きい)"]
fn predecessor_oracle_standard() {
    compare_oracle(MoveRules::standard());
}

/// promotion:one-move-recoveryの保留状態も全列挙し、有限集合上で直前局面表との完全一致を検査する。
#[test]
#[ignore = "ローカルルールの有限状態全列挙(標準規則版と同程度以上)"]
fn predecessor_oracle_one_move_recovery() {
    compare_oracle(
        crate::rules::tests::options_for_test(&[
            LionCounterProtected,
            PromotionOneMoveRecovery,
            RepetitionFourfoldDraw,
            ExhaustionStandard,
        ])
        .moves,
    );
}

/// promotion:zone-with-entry-delayの待機状態も全列挙し、有限集合上で直前局面表との完全一致を検査する。
#[test]
#[ignore = "ローカルルールの有限状態全列挙(標準規則版と同程度以上)"]
fn predecessor_oracle_zone_with_entry_delay() {
    compare_oracle(
        crate::rules::tests::options_for_test(&[
            LionCounterProtected,
            PromotionZoneWithEntryDelay,
            RepetitionFourfoldDraw,
            ExhaustionStandard,
        ])
        .moves,
    );
}

/// deferred-pawn-last-rank-onlyの歩兵保留も全列挙し、有限集合上で直前局面表との完全一致を検査する。
#[test]
#[ignore = "ローカルルールの有限状態全列挙(標準規則版と同程度以上)"]
fn predecessor_oracle_standard_deferred_pawn_last_rank_only() {
    compare_oracle(
        crate::rules::tests::options_for_test(&[
            LionCounterProtected,
            PromotionStandard,
            DeferredPawnLastRankOnly,
            RepetitionFourfoldDraw,
            ExhaustionStandard,
        ])
        .moves,
    );
}
