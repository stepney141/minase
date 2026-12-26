//! フェーズ2aの契約を、mctxの固定出力と合成木の手計算で検証する。
//!
//! 照合する量は経路、訪問回数、最終手、変換済みQ、および方策の目標である。
//! PUCTは未訪問・訪問済み・仮想損失・根の係数を分けて検査し、木の操作は
//! 勝率の視点、確定の順序、衝突、取り消し、容量上限、再利用、深さ上限を検査する。
//! ネットの推論や学習済みの重みは使わない。Moveは合成環境の行動の識別子である。

use std::mem::size_of;

use minase_core::{Move, MoveGenerator, Position, Rules};
use serde::Deserialize;

use super::gumbel::{Gumbel, considered_visits};
use super::puct::{PuctConfig, select_child};
use super::tree::{
    Child, Edge, LeafKind, Node, NodeState, Outcome, Proof, SelectionRule, Tree, TreeError,
};
use crate::search::MAX_PLY;

fn moves(count: usize) -> Vec<Move> {
    let mut moves = Vec::new();
    MoveGenerator::new(Rules::JCSA.moves).generate_moves(&Position::initial(), &mut moves);
    assert!(moves.len() >= count);
    moves.truncate(count);
    moves
}

fn tree(logits: &[f32], value: f32) -> Tree {
    let mut tree = Tree::new(&moves(logits.len()), 1 << 20).unwrap();
    tree.evaluate(&[], logits, value).unwrap();
    tree
}

fn proof(outcome: Outcome, distance: u32, repetition: bool) -> Proof {
    Proof {
        outcome,
        distance,
        repetition,
    }
}

// 根が未確定でも、孫以下の反復打ち切りを投了の抑止に使う。
fn cutoff_descendant(child: Child<'_>) -> Tree {
    let mut tree = tree(&[100.0, -100.0], 0.5);
    let rule = PuctConfig::default();
    let first = tree.select_leaf(SelectionRule::Puct(&rule)).unwrap();
    tree.create_child(&first.path, Child::Pending(&moves(2)))
        .unwrap();
    tree.evaluate(&first.path, &[100.0, -100.0], 0.5).unwrap();
    let second = tree.select_leaf(SelectionRule::Puct(&rule)).unwrap();
    assert_eq!(second.path.len(), 2);
    tree.create_child(&second.path, child).unwrap();
    tree
}

#[test]
fn repetition_cutoff_only_propagates_approximate_results_to_ancestors() {
    let exact_rep_win = proof(Outcome::Win, 0, true);
    for (child, expected, approximate) in [
        (
            Child::Draw {
                value: 0.5,
                approximate: true,
            },
            NodeState::Draw {
                value: 0.5,
                approximate: true,
            },
            true,
        ),
        (
            Child::ApproximateRepetition(Outcome::Win),
            NodeState::ApproximateRepetition(Outcome::Win),
            true,
        ),
        (
            Child::ApproximateRepetition(Outcome::Loss),
            NodeState::ApproximateRepetition(Outcome::Loss),
            true,
        ),
        (
            Child::Proven(proof(Outcome::Win, 0, false)),
            NodeState::Proven(proof(Outcome::Win, 0, false)),
            false,
        ),
        (
            Child::Draw {
                value: 0.5,
                approximate: false,
            },
            NodeState::Draw {
                value: 0.5,
                approximate: false,
            },
            false,
        ),
        (
            Child::Proven(exact_rep_win),
            NodeState::Proven(exact_rep_win),
            false,
        ),
        (
            Child::Proven(Proof {
                outcome: Outcome::Loss,
                ..exact_rep_win
            }),
            NodeState::Proven(Proof {
                outcome: Outcome::Loss,
                ..exact_rep_win
            }),
            false,
        ),
    ] {
        let tree = cutoff_descendant(child);
        let descendant = tree.node(&[0, 0]).unwrap();
        assert_eq!(descendant.state, expected);
        assert_eq!(descendant.has_approximate_result(), approximate);
        if approximate {
            assert_eq!(tree.node(&[0]).unwrap().state, NodeState::Expanded);
            assert_eq!(tree.root().state, NodeState::Expanded);
        }
        assert_eq!(tree.root().has_approximate_result(), approximate);
    }
}

fn terminal(proof: Proof) -> Box<Node> {
    Box::new(Node {
        value: None,
        state: NodeState::Proven(proof),
        edges: Box::new([]),
        value_uncertainty_sum: 0.0,
    })
}

#[test]
fn gumbel_action_keeps_a_proven_win_despite_a_more_visited_unproven_edge() {
    let mut root = statistics_node(&[(0.5, 3, 2.25), (0.5, 1, 1.0)], 0.5);
    root.edges[0].logit = 10.0;
    root.edges[1].logit = 0.0;
    root.edges[1].child = Some(terminal(proof(Outcome::Loss, 0, false)));
    root.state = NodeState::Proven(proof(Outcome::Win, 1, false));
    let gumbel = Gumbel::new(vec![0.0; 2], 2, 1.0).unwrap();
    assert_eq!(gumbel.action(&root, 1.0).unwrap(), 1);
}

#[test]
fn gumbel_action_compares_visits_and_scores_after_excluding_proven_losses() {
    for losing_visits in [1, 4] {
        let mut root = statistics_node(
            &[
                (0.5, losing_visits, f64::from(losing_visits) * 0.5),
                (0.25, 1, 0.5),
                (0.25, 1, 0.5),
            ],
            0.5,
        );
        root.edges[0].logit = 10.0;
        root.edges[1].logit = 0.0;
        root.edges[2].logit = 1.0;
        root.edges[0].child = Some(terminal(proof(Outcome::Win, 0, false)));
        let gumbel = Gumbel::new(vec![0.0; 3], losing_visits + 2, 1.0).unwrap();
        assert_eq!(gumbel.action(&root, 1.0).unwrap(), 2);
    }
}

#[test]
fn gumbel_action_uses_proof_order_when_every_edge_is_a_loss() {
    for (first_distance, second_distance, repetition) in [(0, 20, false), (20, 0, true)] {
        let mut root = statistics_node(&[(0.5, 4, 0.0), (0.5, 1, 0.0)], 0.5);
        root.edges[0].logit = 10.0;
        root.edges[1].logit = 0.0;
        root.edges[0].child = Some(terminal(proof(Outcome::Win, first_distance, false)));
        root.edges[1].child = Some(terminal(proof(Outcome::Win, second_distance, repetition)));
        root.state = NodeState::Proven(proof(Outcome::Loss, second_distance + 1, repetition));
        let gumbel = Gumbel::new(vec![0.0; 2], 5, 1.0).unwrap();
        // 同じ負けなら遅い詰みを選び、反復負けは詰み負けより優先する。
        assert_eq!(gumbel.action(&root, 1.0).unwrap(), 1);
    }
}

#[test]
fn gumbel_action_temperature_only_changes_the_final_choice() {
    // Q=(3/4,1/4,1)、最多訪問2なので、尺度0.1のσQ=(52/15,0,5.2)。
    // 第1辺はlogitでln(2)だけ劣るが、倍率0なら第2辺より得点が高い。
    // 第3辺はlogit + σQも乱数も最大だが、訪問が1回なので最終候補に入らない。
    let stats = [(0.2, 2, 1.5), (0.4, 2, 0.5), (0.4, 1, 1.0)];
    for value_scale in [0.1, 1.0] {
        let gumbel = Gumbel::new(vec![0.0, 100.0, 1000.0], 8, value_scale).unwrap();
        // softmax(logit + σQ)。第3辺を基準にした重みは
        // (exp(-σQmax/3)/2, exp(-σQmax), 1)。
        let weights = [
            (-52.0_f32 * value_scale / 3.0).exp() / 2.0,
            (-52.0_f32 * value_scale).exp(),
            1.0,
        ];
        let total = weights.iter().sum::<f32>();
        for (gumbel_scale, expected) in [(0.0, 0), (1.0, 1)] {
            let mut tree = Tree::with_test_root(statistics_node(&stats, 0.5));
            // 3候補・予算8の第6回は訪問2の辺を比較し、倍率1の乱数で第2辺を選ぶ。
            let selection = tree.select_leaf(SelectionRule::Gumbel(&gumbel)).unwrap();
            assert_eq!(selection.path, [1]);
            assert_eq!(gumbel.action(tree.root(), gumbel_scale).unwrap(), expected);
            let policy = gumbel.policy_target(tree.root()).unwrap();
            assert_eq!(policy.len(), weights.len());
            for (actual, weight) in policy.into_iter().zip(weights) {
                close(actual, weight / total);
            }
            tree.cancel_leaf(&selection.path).unwrap();
        }
    }
}

#[test]
fn gumbel_value_scale_applies_to_root_action_and_interior_selection() {
    let fixture = || {
        let mut node = statistics_node(&[(0.5, 2, 1.5), (0.5, 2, 0.5)], 0.5);
        node.edges[0].logit = 0.0;
        node.edges[1].logit = 10.0;
        node
    };
    // σQは尺度0.1で(5.2,0)、尺度1.0で(52,0)。logitの差10を超えるかで選択が逆転する。
    // 内部節点でも訪問比が等しいため、方策の目標が大きい辺を選ぶ。
    for (value_scale, expected) in [(0.1, 1), (1.0, 0)] {
        let gumbel = Gumbel::new(vec![0.0; 2], 8, value_scale).unwrap();
        let mut tree = Tree::with_test_root(fixture());
        assert_eq!(
            tree.select_leaf(SelectionRule::Gumbel(&gumbel))
                .unwrap()
                .path,
            [expected]
        );
        assert_eq!(gumbel.action(tree.root(), 1.0).unwrap(), expected);
        let mut tree = below_root(fixture());
        let one_move = Gumbel::new(vec![0.0], 8, value_scale).unwrap();
        assert_eq!(
            tree.select_leaf(SelectionRule::Gumbel(&one_move))
                .unwrap()
                .path,
            [0, expected]
        );
    }
}

#[test]
fn gumbel_tree_uses_the_configured_scale_below_root() {
    for (value_scale, expected) in [(0.1, 1), (1.0, 0)] {
        let mut tree = tree(&[0.0], 0.5);
        let gumbel = Gumbel::new(vec![0.0], 3, value_scale).unwrap();
        let first = tree.select_leaf(SelectionRule::Gumbel(&gumbel)).unwrap();
        tree.create_child(&first.path, Child::Pending(&moves(2)))
            .unwrap();
        tree.evaluate(&first.path, &[0.0, 10.0], 0.5).unwrap();
        let second = tree.select_leaf(SelectionRule::Gumbel(&gumbel)).unwrap();
        assert_eq!(second.path, [0, 1]);
        tree.create_child(&second.path, Child::Pending(&moves(1)))
            .unwrap();
        tree.evaluate(&second.path, &[0.0], 0.75).unwrap();
        // 内部節点のQ=(未訪問,1/4)、混合価値3/8から、σQ=(51×尺度,0)。
        // 尺度0.1ではlogit=10の訪問済み辺、1.0ではlogit=0の未訪問辺を選ぶ。
        let third = tree.select_leaf(SelectionRule::Gumbel(&gumbel)).unwrap();
        assert_eq!(&third.path[..2], &[0, expected]);
        tree.cancel_leaf(&third.path).unwrap();
    }
}

#[test]
fn gumbel_rejects_nonpositive_or_nonfinite_value_scales() {
    for value_scale in [0.0, -0.1, f32::NAN, f32::INFINITY, f32::NEG_INFINITY] {
        assert!(matches!(
            Gumbel::new(vec![0.0], 1, value_scale),
            Err(TreeError::InvalidGumbelConfig)
        ));
    }
}

#[test]
fn gumbel_action_rejects_negative_or_nonfinite_temperatures() {
    let mut root = statistics_node(&[(1.0, 1, 0.5)], 0.5);
    let gumbel = Gumbel::new(vec![0.0], 1, 1.0).unwrap();
    for state in [
        NodeState::Expanded,
        NodeState::Proven(proof(Outcome::Win, 1, false)),
        NodeState::Proven(proof(Outcome::Loss, 1, false)),
    ] {
        root.state = state;
        for gumbel_scale in [-0.1, f32::NAN, f32::INFINITY, f32::NEG_INFINITY] {
            assert_eq!(
                gumbel.action(&root, gumbel_scale),
                Err(TreeError::InvalidGumbelConfig)
            );
        }
    }
}

/// 純粋な選択式の入力となる、手計算で指定した統計。
fn statistics_node(statistics: &[(f32, u32, f64)], value: f32) -> Node {
    Node {
        value: Some(value),
        state: NodeState::Expanded,
        edges: moves(statistics.len())
            .into_iter()
            .zip(statistics)
            .map(|(mv, &(policy, visits, value_sum))| Edge {
                mv,
                logit: policy.ln(),
                policy,
                visits,
                value_sum,
                virtual_loss: 0,
                child: None,
            })
            .collect(),
        value_uncertainty_sum: 0.0,
    }
}

fn below_root(node: Node) -> Tree {
    let mut root = statistics_node(&[(1.0, 5, 2.5)], 0.5);
    root.edges[0].child = Some(Box::new(node));
    Tree::with_test_root(root)
}

fn puct_path(tree: &mut Tree, config: &PuctConfig) -> Vec<usize> {
    let selection = tree.select_leaf(SelectionRule::Puct(config)).unwrap();
    tree.cancel_leaf(&selection.path).unwrap();
    selection.path
}

fn close(actual: f32, expected: f32) {
    assert!(
        (actual - expected).abs() <= 1e-5,
        "actual={actual}, expected={expected}"
    );
}

#[derive(Deserialize)]
struct Reference {
    considered_visits: Vec<SequenceCase>,
    cases: Vec<SearchCase>,
}

#[derive(Deserialize)]
struct SequenceCase {
    max_num_considered_actions: usize,
    num_simulations: u32,
    sequence: Vec<u32>,
}

#[derive(Deserialize)]
struct SearchCase {
    name: String,
    num_actions: usize,
    num_simulations: u32,
    value_scale: f32,
    root_gumbel: Vec<f32>,
    nodes: Vec<ReferenceNode>,
    expected: Expected,
}

#[derive(Deserialize)]
struct ReferenceNode {
    path: Vec<usize>,
    prior_logits: Vec<f32>,
    value: f32,
}

#[derive(Deserialize)]
struct Expected {
    action: usize,
    action_weights: Vec<f32>,
    root_children_visits: Vec<u32>,
    root_completed_qvalues: Vec<f32>,
}

fn reference() -> Reference {
    serde_json::from_str(include_str!("testdata/gumbel-mctx.json")).unwrap()
}

// mctx 428bfb7の固定出力をそのまま読み、端数と候補1の列も完全一致で照合する。
#[test]
fn sequential_halving_matches_all_mctx_sequences() {
    for case in reference().considered_visits {
        assert_eq!(
            considered_visits(case.max_num_considered_actions, case.num_simulations).unwrap(),
            case.sequence,
            "m={}, n={}",
            case.max_num_considered_actions,
            case.num_simulations,
        );
    }
}

// 期待値は tools/train/zero/gumbel_reference.py がmctxから採取したものである。
// 最終結果だけでなく各シミュレーションの新規葉も照合し、途中の選択の誤りを検出する。
#[test]
fn gumbel_matches_mctx_paths_visits_action_qvalues_and_policy() {
    let cases = reference().cases;
    for value_scale in [0.1, 1.0] {
        assert!(cases.iter().any(|case| case.value_scale == value_scale));
    }
    for case in cases {
        let actions = moves(case.num_actions);
        let mut tree = Tree::new(&actions, 1 << 20).unwrap();
        let root = &case.nodes[0];
        assert!(root.path.is_empty());
        tree.evaluate(&[], &root.prior_logits, (root.value + 1.0) / 2.0)
            .unwrap();
        let gumbel = Gumbel::new(case.root_gumbel, case.num_simulations, case.value_scale).unwrap();
        assert_eq!(
            gumbel.num_considered(),
            16.min(case.num_actions).min(case.num_simulations as usize)
        );
        assert_eq!(case.nodes.len(), case.num_simulations as usize + 1);
        for (simulation, expected) in case.nodes.iter().enumerate().skip(1) {
            let leaf = tree.select_leaf(SelectionRule::Gumbel(&gumbel)).unwrap();
            assert_eq!(
                leaf.kind,
                LeafKind::New,
                "{} simulation {simulation}",
                case.name
            );
            assert_eq!(
                leaf.path, expected.path,
                "{} simulation {simulation}",
                case.name
            );
            tree.create_child(&leaf.path, Child::Pending(&actions))
                .unwrap();
            tree.evaluate(
                &leaf.path,
                &expected.prior_logits,
                (expected.value + 1.0) / 2.0,
            )
            .unwrap();
        }
        assert_eq!(
            gumbel.action(tree.root(), 1.0).unwrap(),
            case.expected.action,
            "{}",
            case.name
        );
        let visits: Vec<_> = tree.root().edges.iter().map(|edge| edge.visits).collect();
        assert_eq!(visits, case.expected.root_children_visits, "{}", case.name);
        assert_eq!(visits.iter().sum::<u32>(), case.num_simulations);
        let policy = gumbel.policy_target(tree.root()).unwrap();
        assert_eq!(policy.len(), case.expected.action_weights.len());
        for (actual, expected) in policy.into_iter().zip(case.expected.action_weights) {
            close(actual, expected);
        }
        let qvalues = gumbel.completed_qvalues(tree.root()).unwrap();
        assert_eq!(qvalues.len(), case.expected.root_completed_qvalues.len());
        // 完成Qのf32丸め差も尺度に比例する。尺度0.1では絶対誤差1e-5を許す。
        let q_tolerance = 1e-4 * case.value_scale;
        for (actual, expected) in qvalues
            .into_iter()
            .zip(case.expected.root_completed_qvalues)
        {
            assert!(
                (actual - expected).abs() <= q_tolerance,
                "{}: actual={actual}, expected={expected}, tolerance={q_tolerance}",
                case.name
            );
        }
        assert_eq!(
            tree.select_leaf(SelectionRule::Gumbel(&gumbel)),
            Err(TreeError::BudgetExhausted)
        );
    }
}

// Q=(3/4,1/4)、訪問済みの方策=(1/2,1/4)なので重みつき平均は7/12。
// v=1/2、総訪問3から混合価値は9/16。
// c_scale=0.1ならσQ=(5.2,0,3.25)、1.0ならσQ=(52,0,32.5)となる。
#[test]
fn completed_q_uses_policy_weighted_mix_and_single_precision_scale() {
    let node = statistics_node(&[(0.5, 2, 1.5), (0.25, 1, 0.25), (0.25, 0, 0.0)], 0.5);
    for (value_scale, expected) in [(0.1, [5.2, 0.0, 3.25]), (1.0, [52.0, 0.0, 32.5])] {
        let gumbel = Gumbel::new(vec![0.0; 3], 8, value_scale).unwrap();
        let completed = gumbel.completed_qvalues(&node).unwrap();
        assert_eq!(completed.len(), expected.len());
        for (actual, expected) in completed.into_iter().zip(expected) {
            close(actual, expected);
        }
        // 未訪問だけなら全Qがvになり、σは0で、方策は元のsoftmaxに戻る。
        let unvisited = statistics_node(&[(0.5, 0, 0.0), (0.25, 0, 0.0), (0.25, 0, 0.0)], 0.125);
        assert_eq!(gumbel.completed_qvalues(&unvisited).unwrap(), vec![0.0; 3]);
        let policy = gumbel.policy_target(&unvisited).unwrap();
        let expected = [0.5, 0.25, 0.25];
        assert_eq!(policy.len(), expected.len());
        for (actual, expected) in policy.into_iter().zip(expected) {
            close(actual, expected);
        }
    }
}

// 方策が単精度で0へ丸められた訪問済みの辺にも最小正規化数を使う。
#[test]
fn completed_q_clamps_underflowed_prior_before_mixing() {
    let gumbel = Gumbel::new(vec![0.0; 2], 2, 0.1).unwrap();
    let mut node = statistics_node(&[(0.5, 1, 0.25), (0.5, 0, 0.0)], 0.75);
    node.edges[0].logit = -1000.0;
    node.edges[0].policy = 0.0;
    node.edges[1].logit = 0.0;
    node.edges[1].policy = 1.0;
    // 混合価値=(3/4+1/4)/2=1/2なので、変換後は(0,5.1)。
    let values = gumbel.completed_qvalues(&node).unwrap();
    close(values[0], 0.0);
    close(values[1], 5.1);
}

#[test]
fn puct_fpu_counts_each_visited_prior_only_once() {
    let mut node = statistics_node(&[(0.5, 10, 2.0), (0.2, 0, 0.0), (0.3, 0, 0.0)], 0.5);
    node.edges[1].virtual_loss = 1;
    let config = PuctConfig {
        c_base: 28288.0,
        c_init: 0.2,
        c_fpu: 0.1,
        ..PuctConfig::default()
    };
    // S=0.7なら未訪問の辺2が勝つ。訪問のたびに足してS=5.2とすると辺0が勝つ。
    assert_eq!(select_child(&node, false, &config).unwrap(), 2);
}

#[test]
fn puct_fpu_includes_prior_with_virtual_loss_only() {
    let mut node = statistics_node(&[(0.2, 10, 5.0), (0.6, 0, 0.0), (0.2, 0, 0.0)], 0.5);
    node.edges[1].virtual_loss = 1;
    let config = PuctConfig {
        c_base: 28288.0,
        c_init: 0.4,
        c_fpu: 0.3,
        ..PuctConfig::default()
    };
    // S=0.8では辺0、評価待ちを除いたS=0.2では辺2が勝つ。
    assert_eq!(select_child(&node, false, &config).unwrap(), 0);
}

#[test]
fn puct_fpu_includes_prior_after_a_single_completed_visit() {
    let node = statistics_node(&[(0.2, 10, 5.0), (0.6, 1, 0.0), (0.2, 0, 0.0)], 0.5);
    let config = PuctConfig {
        c_base: 28288.0,
        c_init: 0.4,
        c_fpu: 0.3,
        ..PuctConfig::default()
    };
    assert_eq!(select_child(&node, false, &config).unwrap(), 0);
}

// S=0.75のとき、根では第2辺の探索項が勝り、内部ではFPUによる減点で第1辺が勝る。
#[test]
fn puct_fpu_uses_parent_statistics_and_root_fpu_coefficient() {
    let config = PuctConfig {
        c_init: 0.0,
        c_base: 1.0,
        c_fpu: 0.5,
        c_init_root: 0.0,
        c_base_root: 1.0,
        c_fpu_root: 0.0,
    };
    let stats = [(0.75, 4, 3.2), (0.25, 0, 0.0)];
    let mut root = Tree::with_test_root(statistics_node(&stats, 0.1));
    let mut interior = below_root(statistics_node(&stats, 0.1));
    assert_eq!(puct_path(&mut root, &config), [1]);
    assert_eq!(puct_path(&mut interior, &config), [0, 0]);
}

// 同じ統計で、第2辺が勝つ条件は c > 0.5√0.75 / 0.2。
#[test]
fn puct_uses_root_init_and_base() {
    let mut config = PuctConfig {
        c_init: 2.0,
        c_base: 1.0,
        c_fpu: 0.5,
        c_init_root: 0.0,
        c_base_root: 1.0,
        c_fpu_root: 0.5,
    };
    let stats = [(0.75, 4, 3.2), (0.25, 0, 0.0)];
    let mut root = Tree::with_test_root(statistics_node(&stats, 0.1));
    let mut interior = below_root(statistics_node(&stats, 0.1));
    assert_eq!(puct_path(&mut root, &config), [0]);
    assert_eq!(puct_path(&mut interior, &config), [0, 1]);
    config.c_init_root = 2.0;
    let mut root = Tree::with_test_root(statistics_node(&stats, 0.1));
    assert_eq!(puct_path(&mut root, &config), [1]);
    // c_initを同じ2としても、根のbase=100なら探索項が小さく、第1辺を選ぶ。
    config.c_base_root = 100.0;
    let mut root = Tree::with_test_root(statistics_node(&stats, 0.1));
    assert_eq!(puct_path(&mut root, &config), [0]);
}

// sum_win=0なら未訪問Qは0であり、節点のネット価値には置き換えない。
// sum=4でスコアは(0.36ln6,0.2ln6)。ネット価値1を使うと第2辺が勝ってしまう。
#[test]
fn puct_zero_sum_win_does_not_use_network_value() {
    let config = PuctConfig {
        c_init: 0.0,
        c_base: 1.0,
        c_fpu: 0.0,
        c_init_root: 0.0,
        c_base_root: 1.0,
        c_fpu_root: 0.0,
    };
    let mut tree = Tree::with_test_root(statistics_node(&[(0.9, 4, 0.0), (0.1, 0, 0.0)], 1.0));
    assert_eq!(puct_path(&mut tree, &config), [0]);
}

// S=0.75で、減点0.44√0.75は第2辺の探索項の差を超える。平方根を省くと超えない。
#[test]
fn puct_fpu_takes_square_root_and_clamps_negative_parent_q() {
    let mut config = PuctConfig {
        c_init: 0.0,
        c_base: 1.0,
        c_fpu: 0.44,
        c_init_root: 0.0,
        c_base_root: 1.0,
        c_fpu_root: 0.0,
    };
    let mut tree = below_root(statistics_node(&[(0.75, 4, 3.2), (0.25, 0, 0.0)], 0.1));
    assert_eq!(puct_path(&mut tree, &config), [0, 0]);
    // 減点3√0.4で未訪問Qが負になる。0へ丸めなければ第1辺を選んでしまう。
    config.c_fpu = 3.0;
    let mut tree = below_root(statistics_node(&[(0.4, 4, 3.2), (0.6, 0, 0.0)], 0.1));
    assert_eq!(puct_path(&mut tree, &config), [0, 1]);
}

// 訪問がないときのu=1は、最大方策の手を選べるだけの正の探索項を与える。
#[test]
fn puct_first_visit_uses_policy() {
    let mut tree = tree(&[0.0, 3.0_f32.ln()], 0.5);
    assert_eq!(puct_path(&mut tree, &PuctConfig::default()), [1]);
}

#[test]
fn virtual_loss_spreads_pending_leaves_and_collision_preserves_pending_visits() {
    let config = PuctConfig::default();
    let mut tree = tree(&[0.0, 0.0], 0.5);
    let first = tree.select_leaf(SelectionRule::Puct(&config)).unwrap();
    assert_eq!(first.path, [0]);
    tree.create_child(&first.path, Child::Pending(&moves(1)))
        .unwrap();
    let second = tree.select_leaf(SelectionRule::Puct(&config)).unwrap();
    assert_eq!(second.path, [1]);
    tree.create_child(&second.path, Child::Pending(&moves(1)))
        .unwrap();
    let collision = tree.select_leaf(SelectionRule::Puct(&config)).unwrap();
    assert_eq!(collision.path, [0]);
    assert_eq!(collision.kind, LeafKind::Collision);
    for edge in &tree.root().edges {
        assert_eq!(
            (edge.visits, edge.virtual_loss, edge.value_sum),
            (0, 1, 0.0)
        );
    }
    // バッチの評価結果は選択とは逆の順序でも投入できる。
    tree.evaluate(&second.path, &[0.0], 0.75).unwrap();
    tree.evaluate(&first.path, &[0.0], 0.25).unwrap();
    for edge in &tree.root().edges {
        assert_eq!((edge.visits, edge.virtual_loss), (1, 0));
    }
    assert_eq!(tree.root().edges[0].value_sum, 0.75);
    assert_eq!(tree.root().edges[1].value_sum, 0.25);
}

#[test]
fn collision_and_cancellation_restore_virtual_loss_along_the_entire_path() {
    let config = PuctConfig::default();
    let mut tree = tree(&[0.0], 0.5);
    let first = tree.select_leaf(SelectionRule::Puct(&config)).unwrap();
    tree.create_child(&first.path, Child::Pending(&moves(1)))
        .unwrap();
    tree.evaluate(&first.path, &[0.0], 0.25).unwrap();
    let leaf = tree.select_leaf(SelectionRule::Puct(&config)).unwrap();
    assert_eq!(leaf.path, [0, 0]);
    let before = tree.used_bytes();
    tree.create_child(&leaf.path, Child::Pending(&moves(1)))
        .unwrap();
    let collision = tree.select_leaf(SelectionRule::Puct(&config)).unwrap();
    assert_eq!(collision.kind, LeafKind::Collision);
    assert_eq!(collision.path, leaf.path);
    assert_eq!(tree.root().edges[0].virtual_loss, 1);
    assert_eq!(tree.node(&[0]).unwrap().edges[0].virtual_loss, 1);
    tree.cancel_leaf(&leaf.path).unwrap();
    assert_eq!(tree.root().edges[0].virtual_loss, 0);
    assert_eq!(tree.node(&[0]).unwrap().edges[0].virtual_loss, 0);
    assert!(tree.node(&[0]).unwrap().edges[0].child.is_none());
    assert_eq!(tree.used_bytes(), before);
    assert_eq!(tree.root().edges[0].value_sum, 0.75);
    assert_eq!(tree.root().edges[0].visits, 1);
}

#[test]
fn selecting_an_uncreated_edge_twice_is_also_a_collision() {
    let mut tree = tree(&[0.0], 0.5);
    let config = PuctConfig::default();
    let leaf = tree.select_leaf(SelectionRule::Puct(&config)).unwrap();
    assert_eq!(
        tree.select_leaf(SelectionRule::Puct(&config)).unwrap().kind,
        LeafKind::Collision
    );
    assert_eq!(tree.root().edges[0].virtual_loss, 1);
    tree.cancel_leaf(&leaf.path).unwrap();
    assert_eq!(tree.root().edges[0].virtual_loss, 0);
}

// 深さ1,2,3の値を1/4,7/8,3/4とすると、根の増分は3/4,7/8,1/4。
#[test]
fn backup_alternates_win_probability_and_never_counts_root_evaluation() {
    let mut tree = tree(&[0.0], 0.125);
    assert_eq!(
        (tree.root().edges[0].visits, tree.root().edges[0].value_sum),
        (0, 0.0)
    );
    let config = PuctConfig::default();
    for value in [0.25, 0.875, 0.75] {
        let leaf = tree.select_leaf(SelectionRule::Puct(&config)).unwrap();
        tree.create_child(&leaf.path, Child::Pending(&moves(1)))
            .unwrap();
        tree.evaluate(&leaf.path, &[0.0], value).unwrap();
    }
    assert_eq!(
        (tree.root().edges[0].visits, tree.root().edges[0].value_sum),
        (3, 1.875)
    );
    assert_eq!(
        (
            tree.node(&[0]).unwrap().edges[0].visits,
            tree.node(&[0]).unwrap().edges[0].value_sum
        ),
        (2, 0.875)
    );
    assert_eq!(
        (
            tree.node(&[0, 0]).unwrap().edges[0].visits,
            tree.node(&[0, 0]).unwrap().edges[0].value_sum
        ),
        (1, 0.25)
    );
    for path in [vec![], vec![0], vec![0, 0]] {
        assert_eq!(tree.node(&path).unwrap().edges[0].virtual_loss, 0);
    }
}

#[test]
fn all_children_winning_proves_loss_but_a_missing_child_prevents_it() {
    let mut tree = tree(&[0.0, 0.0], 0.5);
    let config = PuctConfig::default();
    let first = tree.select_leaf(SelectionRule::Puct(&config)).unwrap();
    tree.create_child(&first.path, Child::Proven(proof(Outcome::Win, 3, false)))
        .unwrap();
    assert_eq!(tree.root().state, NodeState::Expanded);
    let second = tree.select_leaf(SelectionRule::Puct(&config)).unwrap();
    assert_eq!(second.path, [1]);
    tree.create_child(&second.path, Child::Proven(proof(Outcome::Win, 5, true)))
        .unwrap();
    assert_eq!(
        tree.root().state,
        NodeState::Proven(proof(Outcome::Loss, 6, true))
    );
    assert_eq!(tree.visit_ranking_for_test().best_move(), Some(moves(2)[1]));
    assert_eq!(
        tree.visit_ranking_for_test().principal_variation(),
        vec![moves(2)[1]]
    );
    assert_eq!(tree.root().edges[0].virtual_loss, 0);
    assert_eq!(tree.root().edges[1].virtual_loss, 0);
}

// 同じバッチで先に反復勝ちが判明しても、後に判明した詰み勝ちが優先される。
#[test]
fn losing_child_proves_win_and_later_mate_outranks_repetition() {
    let mut tree = tree(&[0.0, 0.0], 0.5);
    let config = PuctConfig::default();
    let first = tree.select_leaf(SelectionRule::Puct(&config)).unwrap();
    let second = tree.select_leaf(SelectionRule::Puct(&config)).unwrap();
    tree.create_child(&first.path, Child::Proven(proof(Outcome::Loss, 0, true)))
        .unwrap();
    assert_eq!(
        tree.root().state,
        NodeState::Proven(proof(Outcome::Win, 1, true))
    );
    tree.create_child(
        &second.path,
        Child::Proven(proof(Outcome::Loss, 200, false)),
    )
    .unwrap();
    assert_eq!(
        tree.root().state,
        NodeState::Proven(proof(Outcome::Win, 201, false))
    );
    assert_eq!(tree.visit_ranking_for_test().best_move(), Some(moves(2)[1]));
    assert_eq!(tree.root().edges[0].value_sum, 1.0);
    assert_eq!(tree.root().edges[1].value_sum, 1.0);
    let leaf = tree.select_leaf(SelectionRule::Puct(&config)).unwrap();
    assert!(leaf.path.is_empty());
    assert_eq!(leaf.kind, LeafKind::Value(1.0));
    tree.backup_leaf(&leaf.path).unwrap();
}

#[test]
fn proof_propagation_flips_outcome_and_adds_distance_at_every_level() {
    let mut tree = tree(&[0.0], 0.5);
    let config = PuctConfig::default();
    let leaf = tree.select_leaf(SelectionRule::Puct(&config)).unwrap();
    tree.create_child(&leaf.path, Child::Pending(&moves(1)))
        .unwrap();
    tree.evaluate(&leaf.path, &[0.0], 0.5).unwrap();
    let leaf = tree.select_leaf(SelectionRule::Puct(&config)).unwrap();
    tree.create_child(&leaf.path, Child::Proven(proof(Outcome::Loss, 4, true)))
        .unwrap();
    assert_eq!(
        tree.node(&[0]).unwrap().state,
        NodeState::Proven(proof(Outcome::Win, 5, true))
    );
    assert_eq!(
        tree.root().state,
        NodeState::Proven(proof(Outcome::Loss, 6, true))
    );
}

// PUCT自体の契約を検証する。子の視点の勝ちは除外し、子の視点の負けは即座に選ぶ。
#[test]
fn puct_skips_parent_losses_and_immediately_selects_parent_wins() {
    let config = PuctConfig::default();
    let mut node = statistics_node(&[(0.8, 4, 4.0), (0.19, 0, 0.0), (0.01, 0, 0.0)], 0.5);
    node.edges[0].child = Some(terminal(proof(Outcome::Win, 0, false)));
    node.edges[2].child = Some(terminal(proof(Outcome::Loss, 0, true)));
    assert_eq!(select_child(&node, true, &config).unwrap(), 2);
    node.edges[2].child = None;
    assert_eq!(select_child(&node, true, &config).unwrap(), 1);
}

#[test]
fn best_move_uses_logit_without_visits_then_visits_q_and_stable_order() {
    let mut tree = Tree::new(&moves(3), 4096).unwrap();
    let ranking = tree.visit_ranking_for_test();
    assert_eq!(ranking.best_move(), None);
    assert!(ranking.principal_variation().is_empty());
    tree.evaluate(&[], &[0.0, 2.0, 2.0], 0.5).unwrap();
    let ranking = tree.visit_ranking_for_test();
    assert_eq!(ranking.best_move(), Some(moves(3)[1]));
    assert_eq!(ranking.principal_variation(), vec![moves(3)[1]]);
    let mut node = statistics_node(&[(0.6, 2, 0.5), (0.3, 2, 1.0), (0.1, 1, 1.0)], 0.5);
    assert_eq!(node.best_edge(), Some(1));
    node.edges[0].value_sum = 1.0;
    assert_eq!(node.best_edge(), Some(0));
}

#[test]
fn best_move_orders_proven_results_and_treats_draw_as_unproven() {
    let mut node = statistics_node(
        &[
            (0.25, 1, 0.0),
            (0.25, 9, 9.0),
            (0.25, 2, 1.0),
            (0.25, 0, 0.0),
        ],
        0.5,
    );
    node.edges[0].child = Some(terminal(proof(Outcome::Loss, 0, true)));
    node.edges[1].child = Some(terminal(proof(Outcome::Win, 0, true)));
    node.edges[3].child = Some(terminal(proof(Outcome::Loss, 250, false)));
    assert_eq!(node.best_edge(), Some(3));
    node.edges[3].child = Some(terminal(proof(Outcome::Win, 250, false)));
    assert_eq!(node.best_edge(), Some(0));
    node.edges[0].child = Some(terminal(proof(Outcome::Win, 0, false)));
    assert_eq!(node.best_edge(), Some(2));
    node.edges[2].child = Some(Box::new(Node {
        value: None,
        state: NodeState::Draw {
            value: 0.1,
            approximate: true,
        },
        edges: Box::new([]),
        value_uncertainty_sum: 0.0,
    }));
    assert_eq!(node.best_edge(), Some(2));
    node.edges[2].child = Some(terminal(proof(Outcome::Win, 0, false)));
    assert_eq!(node.best_edge(), Some(1));
    // 同じ詰み負けの帯では、終局を遅らせる手を選ぶ。
    node.edges[1].child = Some(terminal(proof(Outcome::Win, 3, false)));
    assert_eq!(node.best_edge(), Some(3));
}

#[test]
fn principal_variation_requires_interior_visits_and_includes_the_draw_move() {
    let mut tree = tree(&[0.0], 0.5);
    let config = PuctConfig::default();
    let action = moves(1)[0];
    let leaf = tree.select_leaf(SelectionRule::Puct(&config)).unwrap();
    tree.create_child(&leaf.path, Child::Pending(&[action]))
        .unwrap();
    tree.evaluate(&leaf.path, &[0.0], 0.5).unwrap();
    assert_eq!(
        tree.visit_ranking_for_test().principal_variation(),
        [action]
    );
    let leaf = tree.select_leaf(SelectionRule::Puct(&config)).unwrap();
    tree.create_child(
        &leaf.path,
        Child::Draw {
            value: 0.75,
            approximate: true,
        },
    )
    .unwrap();
    assert_eq!(
        tree.visit_ranking_for_test().principal_variation(),
        [action, action]
    );
    assert_eq!(tree.node(&[0]).unwrap().edges[0].value_sum, 0.25);
    let leaf = tree.select_leaf(SelectionRule::Puct(&config)).unwrap();
    assert_eq!(leaf.kind, LeafKind::Value(0.75));
    tree.backup_leaf(&leaf.path).unwrap();
    assert_eq!(tree.node(&[0]).unwrap().edges[0].value_sum, 0.5);
    assert_eq!(tree.root().state, NodeState::Expanded);
}

#[test]
fn capacity_errors_preserve_the_tree_and_selection_can_be_cancelled() {
    let actions = moves(2);
    let bytes = size_of::<Node>() + 2 * size_of::<Edge>();
    assert!(matches!(
        Tree::new(&actions, bytes - 1),
        Err(TreeError::CapacityExceeded)
    ));
    let mut tree = Tree::new(&actions, bytes).unwrap();
    tree.evaluate(&[], &[0.0, 0.0], 0.5).unwrap();
    let config = PuctConfig::default();
    let leaf = tree.select_leaf(SelectionRule::Puct(&config)).unwrap();
    assert_eq!(
        tree.create_child(&leaf.path, Child::Unexpanded),
        Err(TreeError::DepthLimit)
    );
    assert_eq!(
        tree.create_child(&leaf.path, Child::Pending(&actions)),
        Err(TreeError::CapacityExceeded)
    );
    assert_eq!(tree.used_bytes(), bytes);
    assert_eq!(tree.root().edges[0].visits, 0);
    assert!(tree.root().edges[0].child.is_none());
    assert_eq!(tree.validate(), Ok(()));
    tree.cancel_leaf(&leaf.path).unwrap();
    assert_eq!(tree.root().edges[0].virtual_loss, 0);
    assert_eq!(tree.visit_ranking_for_test().best_move(), Some(actions[0]));
}

#[test]
fn reroot_discards_siblings_counts_exact_bytes_and_preserves_local_proof_distance() {
    let actions = moves(2);
    let mut tree = tree(&[0.0, 0.0], 0.5);
    let config = PuctConfig::default();
    let first = tree.select_leaf(SelectionRule::Puct(&config)).unwrap();
    let second = tree.select_leaf(SelectionRule::Puct(&config)).unwrap();
    tree.create_child(&first.path, Child::Pending(&actions))
        .unwrap();
    tree.create_child(&second.path, Child::Pending(&actions[..1]))
        .unwrap();
    assert_eq!(
        tree.reroot(&actions[..1]),
        Err(TreeError::PendingSimulation)
    );
    tree.evaluate(&first.path, &[0.0, 0.0], 0.0).unwrap();
    tree.evaluate(&second.path, &[0.0], 1.0).unwrap();
    // 根から見たQの高い第1辺の下へ進み、子から見た負けの辺だけを確定させる。
    let leaf = tree.select_leaf(SelectionRule::Puct(&config)).unwrap();
    assert_eq!(leaf.path, [0, 0]);
    tree.create_child(&leaf.path, Child::Proven(proof(Outcome::Win, 7, true)))
        .unwrap();
    let node_bytes = size_of::<Node>();
    let edge_bytes = size_of::<Edge>();
    assert_eq!(tree.used_bytes(), 4 * node_bytes + 5 * edge_bytes);
    let before = tree.used_bytes();
    assert_eq!(
        tree.reroot(&[actions[1], actions[0]]),
        Err(TreeError::InvalidPath)
    );
    assert_eq!(tree.used_bytes(), before);
    tree.reroot(&actions[..1]).unwrap();
    assert_eq!(tree.used_bytes(), 2 * node_bytes + 2 * edge_bytes);
    assert_eq!(
        tree.node(&[0]).unwrap().state,
        NodeState::Proven(proof(Outcome::Win, 7, true))
    );
    assert_eq!(tree.root().value, Some(0.0));
    assert_eq!(tree.reroot(&actions[..1]), Err(TreeError::InvalidState));
    assert_eq!(tree.used_bytes(), 2 * node_bytes + 2 * edge_bytes);
    // 確定した負けの辺は付け替え後も除外される。
    let leaf = tree.select_leaf(SelectionRule::Puct(&config)).unwrap();
    assert_eq!(leaf.path, [1]);
    tree.cancel_leaf(&leaf.path).unwrap();
}

#[test]
fn depth_limit_leaf_is_evaluated_once_and_remains_unexpanded_after_reroot() {
    let action = moves(1)[0];
    let mut tree = tree(&[0.0], 0.5);
    let config = PuctConfig::default();
    for depth in 1..=MAX_PLY {
        let leaf = tree.select_leaf(SelectionRule::Puct(&config)).unwrap();
        assert_eq!(leaf.path.len(), depth as usize);
        if depth == MAX_PLY {
            assert_eq!(
                tree.create_child(&leaf.path, Child::Pending(&[action])),
                Err(TreeError::DepthLimit)
            );
            assert_eq!(
                tree.create_child(&leaf.path, Child::Proven(proof(Outcome::Win, 1, false))),
                Err(TreeError::DepthLimit)
            );
            tree.create_child(&leaf.path, Child::Unexpanded).unwrap();
            tree.evaluate(&leaf.path, &[], 0.75).unwrap();
        } else {
            tree.create_child(&leaf.path, Child::Pending(&[action]))
                .unwrap();
            tree.evaluate(&leaf.path, &[0.0], 0.5).unwrap();
        }
    }
    let leaf = tree.select_leaf(SelectionRule::Puct(&config)).unwrap();
    assert_eq!(leaf.path.len(), MAX_PLY as usize);
    assert_eq!(leaf.kind, LeafKind::Value(0.75));
    tree.backup_leaf(&leaf.path).unwrap();
    assert_eq!(tree.root().edges[0].visits, MAX_PLY + 1);
    tree.reroot(&vec![action; MAX_PLY as usize]).unwrap();
    assert_eq!(tree.used_bytes(), size_of::<Node>());
    assert_eq!(tree.root().state, NodeState::Unexpanded);
    let leaf = tree.select_leaf(SelectionRule::Puct(&config)).unwrap();
    assert!(leaf.path.is_empty());
    assert_eq!(leaf.kind, LeafKind::Value(0.75));
    tree.backup_leaf(&leaf.path).unwrap();
}

#[test]
fn gumbel_enforces_one_pending_leaf_and_uses_no_virtual_loss() {
    let mut tree = tree(&[0.0, 0.0], 0.5);
    let config = Gumbel::new(vec![0.0, 1.0], 1, 1.0).unwrap();
    assert_eq!(config.num_considered(), 1);
    let leaf = tree.select_leaf(SelectionRule::Gumbel(&config)).unwrap();
    assert_eq!(leaf.path, [1]);
    assert_eq!(tree.root().edges[1].virtual_loss, 0);
    assert_eq!(
        tree.select_leaf(SelectionRule::Gumbel(&config)),
        Err(TreeError::PendingSimulation)
    );
    assert_eq!(
        tree.select_leaf(SelectionRule::Puct(&PuctConfig::default())),
        Err(TreeError::PendingSimulation)
    );
    tree.create_child(&leaf.path, Child::Pending(&moves(1)))
        .unwrap();
    assert_eq!(
        tree.select_leaf(SelectionRule::Gumbel(&config)),
        Err(TreeError::PendingSimulation)
    );
    tree.evaluate(&leaf.path, &[0.0], 0.25).unwrap();
    assert_eq!(tree.root().edges[1].value_sum, 0.75);
    assert_eq!(tree.root().edges[1].virtual_loss, 0);
    assert_eq!(config.action(tree.root(), 1.0).unwrap(), 1);
}

#[test]
fn gumbel_cancellation_releases_the_pending_slot_and_budget() {
    let mut tree = tree(&[0.0], 0.5);
    let config = Gumbel::new(vec![0.0], 2, 1.0).unwrap();
    let before = tree.used_bytes();
    let leaf = tree.select_leaf(SelectionRule::Gumbel(&config)).unwrap();
    tree.create_child(&leaf.path, Child::Pending(&moves(1)))
        .unwrap();
    tree.cancel_leaf(&leaf.path).unwrap();
    assert_eq!(tree.used_bytes(), before);
    let leaf = tree.select_leaf(SelectionRule::Gumbel(&config)).unwrap();
    tree.create_child(
        &leaf.path,
        Child::Draw {
            value: 0.5,
            approximate: true,
        },
    )
    .unwrap();
    let leaf = tree.select_leaf(SelectionRule::Gumbel(&config)).unwrap();
    assert_eq!(leaf.kind, LeafKind::Value(0.5));
    tree.backup_leaf(&leaf.path).unwrap();
    assert_eq!(tree.root().edges[0].visits, 2);
    assert_eq!(config.policy_target(tree.root()).unwrap(), vec![1.0]);
    assert_eq!(
        tree.select_leaf(SelectionRule::Gumbel(&config)),
        Err(TreeError::BudgetExhausted)
    );
}

#[test]
fn invalid_evaluations_preserve_pending_state_and_can_be_retried() {
    let actions = moves(2);
    let mut tree = Tree::new(&actions, 4096).unwrap();
    let config = PuctConfig::default();
    for (logits, value) in [
        (vec![0.0], 0.5),
        (vec![0.0, f32::NAN], 0.5),
        (vec![f32::INFINITY, 0.0], 0.5),
        (vec![0.0, 0.0], f32::NAN),
        (vec![0.0, 0.0], -0.1),
        (vec![0.0, 0.0], 1.1),
    ] {
        assert_eq!(
            tree.evaluate(&[], &logits, value),
            Err(TreeError::InvalidEvaluation)
        );
        assert!(matches!(tree.root().state, NodeState::Pending { .. }));
        assert_eq!(tree.root().value, None);
    }
    tree.evaluate(&[], &[1000.0, 1000.0], 0.5).unwrap();
    assert_eq!(tree.root().edges[0].policy, 0.5);
    let leaf = tree.select_leaf(SelectionRule::Puct(&config)).unwrap();
    tree.create_child(&leaf.path, Child::Pending(&actions))
        .unwrap();
    assert_eq!(
        tree.evaluate(&leaf.path, &[0.0], 0.5),
        Err(TreeError::InvalidEvaluation)
    );
    assert_eq!(tree.root().edges[0].virtual_loss, 1);
    tree.evaluate(&leaf.path, &[0.0, 0.0], 0.0).unwrap();
    assert_eq!(tree.root().edges[0].virtual_loss, 0);
    assert_eq!(
        tree.evaluate(&leaf.path, &[0.0, 0.0], 0.0),
        Err(TreeError::InvalidSelection)
    );
    assert_eq!(tree.root().edges[0].visits, 1);
}

#[test]
fn tree_creation_rejects_empty_root_moves() {
    assert_eq!(Tree::new(&[], 4096).err(), Some(TreeError::EmptyMoves));
}

#[test]
fn gumbel_creation_rejects_invalid_noise_and_budget() {
    for (case, noise, budget) in [
        ("empty noise", vec![], 1),
        ("zero budget", vec![0.0], 0),
        ("infinite noise", vec![f32::INFINITY], 1),
    ] {
        assert_eq!(
            Gumbel::new(noise, budget, 1.0).err(),
            Some(TreeError::InvalidGumbelConfig),
            "{case}"
        );
    }
}

#[test]
fn visit_schedule_rejects_zero_candidates_and_accepts_zero_budget() {
    assert_eq!(considered_visits(0, 1), Err(TreeError::InvalidGumbelConfig));
    assert_eq!(considered_visits(2, 0), Ok(vec![]));
}

#[derive(Debug, PartialEq)]
struct SingleEdgeSnapshot {
    state: NodeState,
    value: Option<f32>,
    used_bytes: usize,
    visits: u32,
    value_sum: f64,
    virtual_loss: u32,
    child_state: Option<NodeState>,
}

fn single_edge_snapshot(tree: &Tree) -> SingleEdgeSnapshot {
    let root = tree.root();
    let [edge] = root.edges.as_ref() else {
        panic!("expected a single root edge");
    };
    SingleEdgeSnapshot {
        state: root.state,
        value: root.value,
        used_bytes: tree.used_bytes(),
        visits: edge.visits,
        value_sum: edge.value_sum,
        virtual_loss: edge.virtual_loss,
        child_state: edge.child.as_deref().map(|child| child.state),
    }
}

#[test]
fn invalid_selection_rules_do_not_change_the_tree() {
    let mut tree = tree(&[0.0], 0.5);
    let before = single_edge_snapshot(&tree);
    let valid = PuctConfig::default();
    let invalid = PuctConfig {
        c_base_root: 0.0,
        ..valid
    };
    let wrong_noise_count = Gumbel::new(vec![0.0, 0.0], 1, 1.0).unwrap();
    for (rule, error) in [
        (SelectionRule::Puct(&invalid), TreeError::InvalidPuctConfig),
        (
            SelectionRule::Gumbel(&wrong_noise_count),
            TreeError::InvalidGumbelConfig,
        ),
    ] {
        assert_eq!(tree.select_leaf(rule), Err(error));
        assert_eq!(single_edge_snapshot(&tree), before, "{error:?}");
        assert_eq!(tree.validate(), Ok(()), "{error:?}");
    }
    let leaf = tree.select_leaf(SelectionRule::Puct(&valid)).unwrap();
    assert_eq!(leaf.path, [0]);
    assert_eq!(leaf.kind, LeafKind::New);
    tree.cancel_leaf(&leaf.path).unwrap();
}

#[test]
fn invalid_child_requests_keep_the_pending_selection_retryable() {
    let mut tree = tree(&[0.0], 0.5);
    let config = PuctConfig::default();
    let leaf = tree.select_leaf(SelectionRule::Puct(&config)).unwrap();
    assert_eq!(leaf.path, [0]);
    let before = single_edge_snapshot(&tree);
    let valid_child = || Child::Draw {
        value: 0.25,
        approximate: false,
    };
    for (path, child, error) in [
        (
            leaf.path.as_slice(),
            Child::Pending(&[]),
            TreeError::EmptyMoves,
        ),
        (
            &leaf.path,
            Child::Draw {
                value: f32::NAN,
                approximate: true,
            },
            TreeError::InvalidEvaluation,
        ),
        (&leaf.path, Child::Unexpanded, TreeError::DepthLimit),
        (&[7], valid_child(), TreeError::InvalidSelection),
    ] {
        assert_eq!(tree.create_child(path, child), Err(error));
        assert_eq!(single_edge_snapshot(&tree), before, "{error:?}");
        assert_eq!(tree.validate(), Ok(()), "{error:?}");
    }
    assert_eq!(tree.cancel_leaf(&leaf.path), Ok(()));

    let leaf = tree.select_leaf(SelectionRule::Puct(&config)).unwrap();
    assert_eq!(
        tree.create_child(&leaf.path, Child::Pending(&[])),
        Err(TreeError::EmptyMoves)
    );
    assert_eq!(tree.create_child(&leaf.path, valid_child()), Ok(()));
    assert_eq!(
        tree.node(&leaf.path).map(|node| node.state),
        Ok(NodeState::Draw {
            value: 0.25,
            approximate: false,
        })
    );
    assert_eq!(tree.validate(), Ok(()));
}

// 確定した勝敗も、根から終端までの選択済みの手順を主変化として返す。
#[test]
fn principal_variation_follows_proven_interior_nodes_to_the_terminal() {
    let actions = moves(1);
    let mut tree = tree(&[0.0], 0.5);
    let config = PuctConfig::default();
    for _ in 0..2 {
        let leaf = tree.select_leaf(SelectionRule::Puct(&config)).unwrap();
        tree.create_child(&leaf.path, Child::Pending(&actions))
            .unwrap();
        tree.evaluate(&leaf.path, &[0.0], 0.5).unwrap();
    }
    let leaf = tree.select_leaf(SelectionRule::Puct(&config)).unwrap();
    tree.create_child(&leaf.path, Child::Proven(proof(Outcome::Loss, 0, false)))
        .unwrap();
    assert_eq!(
        tree.root().state,
        NodeState::Proven(proof(Outcome::Win, 3, false))
    );
    assert_eq!(
        tree.visit_ranking_for_test().principal_variation(),
        vec![actions[0]; 3]
    );
}

#[test]
fn puct_and_best_move_keep_approximate_repetition_children_in_unproven_competition() {
    let config = PuctConfig {
        c_init: 1.5,
        c_base: 10.0,
        c_fpu: 0.0,
        c_init_root: 1.5,
        c_base_root: 10.0,
        c_fpu_root: 0.0,
    };
    let approximate = |outcome| {
        Box::new(Node {
            value: None,
            state: NodeState::ApproximateRepetition(outcome),
            edges: Box::new([]),
            value_uncertainty_sum: 0.0,
        })
    };
    let moves = moves(3);

    // 辺0の厳密な負けは除外し、辺1の近似の負けは探索項が辺2を上回るので再選択する。
    // 最善手は近似の勝敗ではなく、辺1と辺2の訪問数で決める。
    for (approx_visits, best) in [(1, 2), (5, 1)] {
        let mut node = statistics_node(
            &[(0.7, 1, 0.0), (0.29, approx_visits, 0.0), (0.01, 4, 0.4)],
            0.5,
        );
        node.edges[0].child = Some(terminal(proof(Outcome::Win, 0, false)));
        node.edges[1].child = Some(approximate(Outcome::Win));
        let mut tree = Tree::with_test_root(node);
        assert_eq!(
            tree.visit_ranking_for_test().best_move(),
            Some(moves[best]),
            "approx_visits={approx_visits}"
        );
        let leaf = tree.select_leaf(SelectionRule::Puct(&config)).unwrap();
        assert_eq!(leaf.path, [1], "approx_visits={approx_visits}");
        assert_eq!(leaf.kind, LeafKind::Value(1.0));
    }

    let win_node = |other_visits| {
        let mut node = statistics_node(
            &[
                (0.05, 1, 1.0),
                (0.94, 0, 0.0),
                (0.01, other_visits, f64::from(other_visits)),
            ],
            0.5,
        );
        node.edges[0].child = Some(approximate(Outcome::Loss));
        node
    };
    // 近似の勝ちの辺0を即座に選ばず、探索項の大きい未訪問の辺1を選ぶ。
    for (other_visits, best) in [(1, 0), (2, 2)] {
        let mut tree = Tree::with_test_root(win_node(other_visits));
        assert_eq!(
            tree.visit_ranking_for_test().best_move(),
            Some(moves[best]),
            "other_visits={other_visits}"
        );
        let leaf = tree.select_leaf(SelectionRule::Puct(&config)).unwrap();
        assert_eq!(leaf.path, [1], "other_visits={other_visits}");
        assert_eq!(leaf.kind, LeafKind::New);
    }

    // 証明が親へ伝播する前の過渡状態では、PUCTも厳密な勝ちの辺2を即座に選ぶ。
    let mut transition = win_node(1);
    transition.edges[2].child = Some(terminal(proof(Outcome::Loss, 0, true)));
    assert_eq!(select_child(&transition, true, &config).unwrap(), 2);
    let tree = Tree::with_test_root(transition);
    assert_eq!(tree.visit_ranking_for_test().best_move(), Some(moves[2]));
}
