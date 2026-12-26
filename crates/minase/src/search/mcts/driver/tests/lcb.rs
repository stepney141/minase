//! 根の順位と、同じ順位から得る対局・診断の結果を合成木で検証する。

use super::*;
use crate::search::mcts::engine::pv_lines;
use crate::search::mcts::move_stats;
use crate::search::mcts::tree::{Edge, Node, rank_root_edges};
use minase_core::notation::usi;

fn candidate(state: NodeState, uncertainty: f64) -> Box<Node> {
    Box::new(Node {
        edges: Box::new([]),
        value: matches!(state, NodeState::Expanded | NodeState::Unexpanded).then_some(0.5),
        state,
        value_uncertainty_sum: uncertainty,
    })
}

fn expanded(uncertainty: f64) -> Box<Node> {
    candidate(NodeState::Expanded, uncertainty)
}

fn draw(uncertainty: f64) -> Box<Node> {
    candidate(
        NodeState::Draw {
            value: 0.5,
            approximate: false,
        },
        uncertainty,
    )
}

fn root(stats: impl IntoIterator<Item = (u32, f64, Box<Node>)>) -> Node {
    let mut root = *expanded(0.0);
    root.edges = initial()
        .root_moves()
        .iter()
        .zip(stats)
        .map(|(&mv, (visits, value_sum, child))| Edge {
            mv,
            visits,
            value_sum,
            child: Some(child),
            logit: 0.0,
            policy: 0.0,
            virtual_loss: 0,
        })
        .collect();
    root
}

fn assert_order<const N: usize>(root: &Node, ratio: u32, indices: [usize; N]) {
    let expected = indices.map(|index| root.edges[index].mv);
    let ranking = rank_root_edges(root, ratio);
    assert_eq!(
        ranking.edges().map(|edge| edge.mv).collect::<Vec<_>>(),
        expected,
        "ratio={ratio}"
    );
}

fn l1() -> Node {
    root([
        (100, 55.0, expanded(0.0)),
        (60, 31.2, expanded(14.976)),
        (10, 9.0, expanded(0.9)),
    ])
}

#[test]
fn lcb_ranks_eligible_edges_above_visit_count_with_strict_ratio() {
    let root = l1();
    // LCBはA=0.325、B=0.4825、C=0.675。訪問比は順に100%、60%、10%。
    for (ratio, expected) in [
        (50, [1, 0, 2]),
        (10, [1, 0, 2]),
        (5, [2, 1, 0]),
        (60, [0, 1, 2]),
        (100, [0, 1, 2]),
        (u32::MAX, [0, 1, 2]),
    ] {
        assert_order(&root, ratio, expected);
    }
}

#[test]
fn lcb_excludes_single_visit_and_fixed_children() {
    let fixed_states = [
        (draw(1.0), 2.0),
        (candidate(NodeState::Unexpanded, 1.0), 2.0),
        (
            candidate(NodeState::ApproximateRepetition(Outcome::Loss), 0.0),
            4.0,
        ),
    ];
    for (child, value_sum) in fixed_states {
        let state = child.state;
        let root = root([
            (5, 2.5, expanded(0.0)),
            (4, value_sum, child),
            (1, 0.9, expanded(0.09)),
        ]);
        let expected = [0, 1, 2].map(|index| root.edges[index].mv);
        for ratio in [10, 100] {
            let ranking = rank_root_edges(&root, ratio);
            assert_eq!(
                ranking.edges().map(|edge| edge.mv).collect::<Vec<_>>(),
                expected,
                "{state:?}, ratio={ratio}"
            );
        }
    }
}

#[test]
fn lcb_does_not_prefer_a_draw_leaf_with_small_variance() {
    let root = root([(600, 318.0, expanded(113.46)), (310, 155.0, draw(77.5))]);
    // Dは対象ならLCB≈0.4927でAの≈0.4848を上回るが、固定値なので対象外。
    assert_order(&root, 50, [0, 1]);
}

#[test]
fn lcb_preserves_proof_order_and_uses_only_unproven_visits_for_the_threshold() {
    let proven = |outcome| {
        candidate(
            NodeState::Proven(Proof {
                outcome,
                distance: 0,
                repetition: false,
            }),
            0.0,
        )
    };
    let root = root([
        (1, 1.0, proven(Outcome::Loss)),
        (10, 5.0, expanded(0.0)),
        (6, 3.12, expanded(1.4976)),
        (1000, 0.0, proven(Outcome::Win)),
    ]);
    assert_order(&root, 50, [0, 2, 1, 3]);
    assert_order(&root, 100, [0, 1, 2, 3]);
}

#[test]
fn lcb_keeps_ties_stable_uses_logits_without_visits_and_skips_pending_root() {
    let mut root = root([(2, 1.0, expanded(0.5)), (2, 1.0, expanded(0.5))]);
    root.edges[1].logit = 1.0;
    assert_order(&root, 50, [0, 1]);
    for edge in &mut root.edges {
        edge.visits = 0;
        edge.value_sum = 0.0;
        edge.child = None;
    }
    assert_order(&root, 100, [1, 0]);
    root.state = NodeState::Pending { unexpanded: false };
    assert_order(&root, 50, []);
}

#[test]
fn lcb_eligible_move_beats_the_more_visited_fixed_leaf_only_above_its_ratio() {
    let root = root([(500, 250.0, draw(125.0)), (300, 150.0, expanded(0.0))]);
    assert_order(&root, 50, [1, 0]);
    for ratio in [60, 100] {
        assert_order(&root, ratio, [0, 1]);
    }
}

#[test]
fn lcb_includes_a_move_with_exactly_two_visits() {
    let root = root([(3, 1.5, draw(0.75)), (2, 1.0, expanded(0.5))]);
    assert_order(&root, 50, [1, 0]);
}

#[test]
fn lcb_ties_prefer_more_visits_regardless_of_input_order() {
    // 両方のLCBは−0.25。Qは訪問の少ない方が大きい。
    let mut root = root([(3, 1.5, expanded(0.75)), (6, 0.75, expanded(0.65625))]);
    assert_order(&root, 10, [1, 0]);
    root.edges.swap(0, 1);
    assert_order(&root, 10, [0, 1]);
}

#[test]
fn lcb_ties_with_equal_visits_prefer_higher_q_regardless_of_input_order() {
    // 両方のLCBは0.25で、Qはそれぞれ0.5と0.75。
    let mut root = root([(9, 4.5, expanded(2.25)), (9, 6.75, expanded(0.9375))]);
    assert_order(&root, 10, [1, 0]);
    root.edges.swap(0, 1);
    assert_order(&root, 10, [0, 1]);
}

#[test]
fn lcb_ranking_drives_best_move_score_multipv_and_move_statistics() {
    let mut root = l1();
    let [a, b, c] = std::array::from_fn(|index| root.edges[index].mv);
    let mut position = Position::initial();
    position.make_move_unchecked(b, Rules::JCSA.moves);
    let replies = legal_moves(&position);
    let (x, y) = (replies[0], replies[1]);
    root.edges[1].child.as_mut().unwrap().edges = [(x, 34, 17.0, 0.0), (y, 25, 14.0, 6.16)]
        .into_iter()
        .map(|(mv, visits, value_sum, uncertainty)| Edge {
            mv,
            visits,
            value_sum,
            logit: 0.0,
            policy: 0.5,
            virtual_loss: 0,
            child: Some(expanded(uncertainty)),
        })
        .collect();
    let mut driver = Driver::new(initial(), CAPACITY, DrawValue::SelfPlay).unwrap();
    driver.tree = Tree::with_test_root(root);
    let tree = driver.tree();
    let position = Position::initial();
    for (ratio, order, pv, scores) in [
        (50, [b, a, c], vec![b, x], [48, 120]),
        (100, [a, b, c], vec![a], [120, 48]),
    ] {
        let ranking = tree.rank_root_edges(ratio);
        assert_eq!(ranking.best_move(), Some(order[0]));
        assert_eq!(ranking.principal_variation(), pv);
        let score = ranking.score(600.0).unwrap();
        assert_eq!(score, scores[0]);
        let lines = pv_lines(&ranking, 2, score, 600.0);
        let [first, second] = lines.as_slice() else {
            panic!("expected two PV lines")
        };
        assert_eq!(first.moves, pv);
        assert_eq!(second.moves.first(), Some(&order[1]));
        assert_eq!([first.score, second.score], scores.map(Some));
        let rows = move_stats::lines(&position, tree, &ranking, 171, Duration::ZERO, None);
        let moves = rows[1..]
            .iter()
            .map(|row| row.split_whitespace().nth(2).unwrap())
            .collect::<Vec<_>>();
        assert_eq!(moves, order.map(|mv| usi::text_generated(&position, mv)));
    }
}
