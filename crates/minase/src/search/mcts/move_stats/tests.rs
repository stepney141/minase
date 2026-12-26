use super::*;
use crate::search::mcts::puct::PuctConfig;
use crate::search::mcts::tree::{Child, Edge, Node, Proof, SelectionRule};
use minase_core::{Game, Move, Rules};

fn moves() -> Vec<Move> {
    Game::from_position(Rules::JCSA, Position::initial()).legal_moves()
}

fn node(state: NodeState, edges: Vec<Edge>) -> Node {
    Node {
        value: None,
        state,
        edges: edges.into_boxed_slice(),
        value_uncertainty_sum: 0.0,
    }
}

fn proof(outcome: Outcome, distance: u32, repetition: bool) -> Proof {
    Proof {
        outcome,
        distance,
        repetition,
    }
}

#[test]
fn ranked_edges_follow_proofs_visits_q_logits_and_stable_ties() {
    let moves = moves();
    let mut edges: Vec<_> = moves[..11]
        .iter()
        .map(|&mv| Edge {
            mv,
            logit: 0.0,
            policy: 0.0,
            visits: 0,
            virtual_loss: 0,
            value_sum: 0.0,
            child: None,
        })
        .collect();
    for (index, outcome, distance) in [
        (0, Outcome::Win, 1),
        (3, Outcome::Loss, 4),
        (5, Outcome::Win, 6),
        (7, Outcome::Loss, 1),
    ] {
        edges[index].child = Some(Box::new(node(
            NodeState::Proven(proof(outcome, distance, false)),
            vec![],
        )));
    }
    for (index, visits, value_sum) in [(1, 2, 0.5), (4, 2, 1.5), (6, 3, 0.0), (8, 2, 1.5)] {
        edges[index].visits = visits;
        edges[index].value_sum = value_sum;
    }
    edges[2].logit = 1.0;
    edges[9].logit = 2.0;
    edges[10].logit = 2.0;
    let tree = Tree::with_test_root(node(
        NodeState::Proven(proof(Outcome::Win, 2, false)),
        edges,
    ));
    // 親の勝ち7,3は短い順。未確定6,4,8,1は訪問数とQの順。
    // 未訪問9,10,2はlogit順、同値は元の順。親の負け5,0は長い順。
    let expected = [
        (7, 0, 0.0, "-", "win distance 2"),
        (3, 0, 0.0, "-", "win distance 5"),
        (6, 3, 0.0, "0", "none"),
        (4, 2, 1.5, "0.75", "none"),
        (8, 2, 1.5, "0.75", "none"),
        (1, 2, 0.5, "0.25", "none"),
        (9, 0, 0.0, "-", "none"),
        (10, 0, 0.0, "-", "none"),
        (2, 0, 0.0, "-", "none"),
        (5, 0, 0.0, "-", "loss distance 7"),
        (0, 0, 0.0, "-", "loss distance 2"),
    ];
    let position = Position::initial();
    let ranking = tree.visit_ranking_for_test();
    let output = lines(&position, &tree, &ranking, 10, Duration::ZERO, None);
    assert_eq!(output.len(), 1 + expected.len());
    for (line, (index, visits, value_sum, q, result)) in output[1..].iter().zip(expected) {
        let mv = usi::text_generated(&position, moves[index]);
        assert_eq!(
            line,
            &format!(
                "movestats move {mv} visits {visits} value-sum {value_sum} q {q} prior 0 value - result {result}"
            )
        );
    }
    assert_eq!(ranking.best_move(), Some(moves[7]));
    assert!(
        tree.root()
            .edges
            .iter()
            .map(|edge| edge.mv)
            .eq(moves[..11].iter().copied())
    );
    let pending = Tree::new(&moves[..11], 4096).unwrap();
    let root = pending.root();
    assert!(pending.visit_ranking_for_test().edges().next().is_none());
    assert_eq!(root.best_edge(), None);
}

fn evaluated_tree() -> Tree {
    let mut tree = Tree::new(&moves()[..3], 1_000_000).unwrap();
    tree.evaluate(&[], &[0.0; 3], 0.5).unwrap();
    tree
}

#[test]
fn statistics_follow_backup_and_reused_visit_identity() {
    let mut tree = evaluated_tree();
    let config = PuctConfig::default();
    let selection = tree.select_leaf(SelectionRule::Puct(&config)).unwrap();
    let index = selection.path[0];
    tree.create_child(&selection.path, Child::Pending(&moves()[..1]))
        .unwrap();
    tree.evaluate(&selection.path, &[0.0], 0.25).unwrap();
    // 子の初回評価0.25を親では0.75として1回逆伝播する。
    let output = lines(
        &Position::initial(),
        &tree,
        &tree.visit_ranking_for_test(),
        2,
        Duration::from_micros(12345),
        None,
    );
    assert_eq!(
        output[0],
        format!(
            "movestats root simulations 2 reused 0 visits 1 value 0.5 tree-bytes {} capacity-bytes 1000000 elapsed-ms 12 soft-ms - hard-ms - result none",
            tree.used_bytes()
        )
    );
    assert_eq!(
        output[1],
        format!(
            "movestats move {} visits 1 value-sum 0.75 q 0.75 prior {} value 0.75 result none",
            usi::text_generated(&Position::initial(), tree.root().edges[index].mv),
            tree.root().edges[index].policy
        )
    );
    for line in &output[2..] {
        assert!(line.contains("visits 0 value-sum 0 q -"));
        assert!(line.ends_with("value - result none"));
    }
    assert_eq!(output.len(), tree.root().edges.len() + 1);
    let expected = std::iter::once(index).chain((0..3).filter(|&other| other != index));
    for (line, index) in output[1..].iter().zip(expected) {
        assert_eq!(
            line.split_whitespace().nth(2).unwrap(),
            usi::text_generated(&Position::initial(), tree.root().edges[index].mv)
        );
    }
    let budget = (Duration::from_micros(23567), Duration::from_micros(45678));
    // 根を再評価しただけなら今回S=1、以前の辺の訪問1回を持ち越す。
    let reused = lines(
        &Position::initial(),
        &tree,
        &tree.visit_ranking_for_test(),
        1,
        Duration::ZERO,
        Some(budget),
    );
    assert!(reused[0].contains("simulations 1 reused 1 visits 1"));
    assert!(reused[0].contains("soft-ms 23 hard-ms 45"));
}

#[test]
fn results_distinguish_proofs_draws_and_approximation_without_inventing_values() {
    for (child, expected, root_result) in [
        (
            Child::Proven(proof(Outcome::Loss, 2, false)),
            "win distance 3",
            "win distance 3",
        ),
        (
            Child::Proven(proof(Outcome::Loss, 2, true)),
            "win distance 3 repetition",
            "win distance 3 repetition",
        ),
        (
            Child::Proven(proof(Outcome::Win, 2, false)),
            "loss distance 3",
            "none",
        ),
        (
            Child::Proven(proof(Outcome::Win, 2, true)),
            "loss distance 3 repetition",
            "none",
        ),
        (
            Child::ApproximateRepetition(Outcome::Loss),
            "win repetition approximate",
            "none",
        ),
        (
            Child::ApproximateRepetition(Outcome::Win),
            "loss repetition approximate",
            "none",
        ),
        (
            Child::Draw {
                value: 0.5,
                approximate: false,
            },
            "draw",
            "none",
        ),
        (
            Child::Draw {
                value: 0.5,
                approximate: true,
            },
            "draw approximate",
            "none",
        ),
    ] {
        let mut tree = evaluated_tree();
        let selection = tree
            .select_leaf(SelectionRule::Puct(&PuctConfig::default()))
            .unwrap();
        let index = selection.path[0];
        tree.create_child(&selection.path, child).unwrap();
        let output = lines(
            &Position::initial(),
            &tree,
            &tree.visit_ranking_for_test(),
            2,
            Duration::ZERO,
            None,
        );
        let prefix = format!(
            "movestats move {} ",
            usi::text_generated(&Position::initial(), tree.root().edges[index].mv)
        );
        let row = output
            .iter()
            .find(|line| line.starts_with(&prefix))
            .unwrap();
        assert!(
            row.ends_with(&format!("value - result {expected}")),
            "{row}"
        );
        assert!(
            output[0].ends_with(&format!("result {root_result}")),
            "{}",
            output[0]
        );
    }

    // 孫にだけ反復近似を含む展開済みの子では、根もmove行もresult noneとなる。
    for grandchild_outcome in [Outcome::Loss, Outcome::Win] {
        let choices = moves();
        let mut tree = Tree::new(&choices[..1], 1_000_000).unwrap();
        tree.evaluate(&[], &[0.0], 0.5).unwrap();
        let config = PuctConfig::default();
        let first = tree.select_leaf(SelectionRule::Puct(&config)).unwrap();
        tree.create_child(&first.path, Child::Pending(&choices[..1]))
            .unwrap();
        tree.evaluate(&first.path, &[0.0], 0.25).unwrap();
        let second = tree.select_leaf(SelectionRule::Puct(&config)).unwrap();
        tree.create_child(
            &second.path,
            Child::ApproximateRepetition(grandchild_outcome),
        )
        .unwrap();
        assert!(tree.root().has_approximate_result());
        let output = lines(
            &Position::initial(),
            &tree,
            &tree.visit_ranking_for_test(),
            3,
            Duration::ZERO,
            None,
        );
        assert!(output[0].ends_with("result none"), "{}", output[0]);
        assert!(
            output[1].ends_with("value 0.75 result none"),
            "{}",
            output[1]
        );
    }
}

#[test]
#[should_panic(expected = "S=0, R=0")]
fn zero_simulations_violate_root_accounting() {
    let tree = evaluated_tree();
    lines(
        &Position::initial(),
        &tree,
        &tree.visit_ranking_for_test(),
        0,
        Duration::ZERO,
        None,
    );
}

#[test]
#[should_panic(expected = "S=2, R=0")]
fn negative_reused_visits_violate_root_accounting() {
    let tree = evaluated_tree();
    lines(
        &Position::initial(),
        &tree,
        &tree.visit_ranking_for_test(),
        2,
        Duration::ZERO,
        None,
    );
}

#[test]
fn repeated_backups_sum_parent_values_and_keep_the_child_network_value() {
    let choices = moves();
    let mut tree = Tree::new(&choices[..1], 1_000_000).unwrap();
    tree.evaluate(&[], &[0.0], 0.5).unwrap();
    let config = PuctConfig::default();
    let first = tree.select_leaf(SelectionRule::Puct(&config)).unwrap();
    tree.create_child(&first.path, Child::Pending(&choices[..1]))
        .unwrap();
    tree.evaluate(&first.path, &[0.0], 0.25).unwrap();
    let second = tree.select_leaf(SelectionRule::Puct(&config)).unwrap();
    tree.create_child(&second.path, Child::Pending(&choices[..1]))
        .unwrap();
    tree.evaluate(&second.path, &[0.0], 0.125).unwrap();
    // 深さ1の0.25は親で0.75、深さ2の0.125は2回反転して0.125となる。
    // 和は0.875、2回の平均は0.4375。子自身のネットの価値は再評価しない。
    let output = lines(
        &Position::initial(),
        &tree,
        &tree.visit_ranking_for_test(),
        3,
        Duration::ZERO,
        None,
    );
    assert!(output[1].contains("visits 2 value-sum 0.875 q 0.4375"));
    assert!(output[1].ends_with("value 0.75 result none"));
}

#[test]
fn statistics_preserve_f64_complements_without_decimal_rounding() {
    let mut tree = evaluated_tree();
    let selection = tree
        .select_leaf(SelectionRule::Puct(&PuctConfig::default()))
        .unwrap();
    tree.create_child(&selection.path, Child::Pending(&moves()[..1]))
        .unwrap();
    let child_value = 1.0e-10_f32;
    tree.evaluate(&selection.path, &[0.0], child_value).unwrap();
    let output = lines(
        &Position::initial(),
        &tree,
        &tree.visit_ranking_for_test(),
        2,
        Duration::ZERO,
        None,
    );
    let words: Vec<_> = output[1].split_whitespace().collect();
    let expected = 1.0 - f64::from(child_value);
    assert_ne!(expected, f64::from(1.0_f32 - child_value));
    for key in ["value-sum", "value"] {
        let index = words.iter().position(|word| *word == key).unwrap();
        assert_eq!(words[index + 1].parse::<f64>().unwrap(), expected);
    }
}
