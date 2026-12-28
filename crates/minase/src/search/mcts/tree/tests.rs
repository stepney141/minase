//! 木の不変条件と、選択・逆伝播・付け替えの契約を検証する。
use super::*;
use crate::search::mcts::test_support::legal_moves;
use minase_core::Position;

fn moves() -> Vec<Move> {
    legal_moves(&Position::initial())[..2].to_vec()
}

fn tree() -> Tree {
    let mut tree = Tree::new(&moves(), 1 << 20).unwrap();
    tree.evaluate(&[], &[0.0; 2], 0.5).unwrap();
    tree
}

fn select(tree: &mut Tree) -> Selection {
    tree.select_leaf(SelectionRule::Puct(&PuctConfig::default()))
        .unwrap()
}

fn fpu_fixture() -> (Tree, PuctConfig) {
    let actions = legal_moves(&Position::initial());
    let mut tree = Tree::new(&actions[..1], 1 << 20).unwrap();
    tree.evaluate(&[], &[0.0], 0.5).unwrap();
    let config = PuctConfig {
        c_init: 0.12,
        c_fpu: 0.5,
        c_base: 28288.0,
        ..PuctConfig::default()
    };
    let rule = SelectionRule::Puct(&config);
    let n = tree.select_leaf(rule).unwrap();
    tree.create_child(&n.path, Child::Pending(&actions[..3]))
        .unwrap();
    tree.evaluate(&n.path, &[0.1_f32.ln(), 0.8_f32.ln(), 0.1_f32.ln()], 0.5)
        .unwrap();
    let n = tree.root.edges[0].child.as_mut().unwrap();
    n.edges[0].child = Some(Box::new(Node::new(
        &[],
        NodeState::Draw {
            value: 0.2,
            approximate: false,
        },
    )));
    let q = 1.0 - f64::from(0.2_f32);
    n.edges[0].visits = 10;
    n.edges[0].value_sum = 10.0 * q;
    n.edges[0].child.as_mut().unwrap().value_uncertainty_sum = 1.6;
    tree.root.edges[0].visits = 11;
    tree.root.edges[0].value_sum = 10.5 - 10.0 * q;
    tree.root.edges[0]
        .child
        .as_mut()
        .unwrap()
        .value_uncertainty_sum = 1.85;
    tree.used_bytes = tree.root.subtree_bytes();
    (tree, config)
}

#[test]
fn fpu_pending_prior_is_removed_on_cancel_and_kept_on_backup() {
    for (complete, next) in [(false, 1), (true, 0)] {
        let (mut tree, config) = fpu_fixture();
        let rule = SelectionRule::Puct(&config);
        let pending = tree.select_leaf(rule).unwrap();
        assert_eq!(
            pending,
            Selection {
                path: vec![0, 1],
                kind: LeafKind::New
            }
        );
        let fixed = tree.select_leaf(rule).unwrap();
        assert_eq!(
            fixed,
            Selection {
                path: vec![0, 0],
                kind: LeafKind::Value(0.2)
            }
        );
        if complete {
            tree.create_child(&pending.path, Child::Pending(&moves()))
                .unwrap();
            tree.evaluate(&pending.path, &[0.0; 2], 0.5).unwrap();
        } else {
            tree.cancel_leaf(&pending.path).unwrap();
        }
        tree.backup_leaf(&fixed.path).unwrap();
        assert_eq!(
            tree.select_leaf(rule).unwrap().path,
            [0, next],
            "complete={complete}"
        );
    }
}

fn uncertainty_fixture() -> (Tree, PuctConfig) {
    let moves = moves();
    let mut tree = Tree::new(&moves[..1], 1 << 20).unwrap();
    tree.evaluate(&[], &[0.0], 0.5).unwrap();
    let config = PuctConfig {
        c_init: 1.0,
        c_fpu: 0.0,
        c_base: 28288.0,
        ..PuctConfig::default()
    };
    let rule = SelectionRule::Puct(&config);
    let n = tree.select_leaf(rule).unwrap();
    tree.create_child(&n.path, Child::Pending(&moves)).unwrap();
    tree.evaluate(&n.path, &[0.0; 2], 0.7).unwrap();
    let l = tree.select_leaf(rule).unwrap();
    assert_eq!(l.path, [0, 0]);
    tree.create_child(&l.path, Child::Pending(&moves[..1]))
        .unwrap();
    tree.evaluate(&l.path, &[0.0], 0.8).unwrap();
    let d = tree.select_leaf(rule).unwrap();
    assert_eq!(d.path, [0, 1]);
    tree.create_child(
        &d.path,
        Child::Draw {
            value: 0.4,
            approximate: false,
        },
    )
    .unwrap();
    (tree, config)
}

fn assert_uncertainty(tree: &Tree, path: &[usize], expected: f64) {
    let actual = tree.node(path).unwrap().value_uncertainty_sum;
    assert!(
        (actual - expected).abs() < 1e-7,
        "{path:?}: {actual} != {expected}"
    );
}

#[test]
fn uncertainty_backup_counts_evaluated_and_fixed_leaves_but_not_cancelled_visits() {
    let (mut tree, config) = uncertainty_fixture();
    assert_uncertainty(&tree, &[], 0.0);
    assert_uncertainty(&tree, &[0], 0.61);
    assert_uncertainty(&tree, &[0, 0], 0.16);
    assert_uncertainty(&tree, &[0, 1], 0.24);
    let rule = SelectionRule::Puct(&config);
    let d = tree.select_leaf(rule).unwrap();
    assert_eq!(d.path, [0, 1]);
    assert_eq!(d.kind, LeafKind::Value(0.4));
    assert_uncertainty(&tree, &[0], 0.61);
    assert_uncertainty(&tree, &[0, 1], 0.24);
    tree.cancel_leaf(&d.path).unwrap();
    assert_uncertainty(&tree, &[0], 0.61);
    assert_uncertainty(&tree, &[0, 1], 0.24);
    let d = tree.select_leaf(rule).unwrap();
    assert_eq!(d.path, [0, 1]);
    tree.backup_leaf(&d.path).unwrap();
    assert_uncertainty(&tree, &[], 0.0);
    assert_uncertainty(&tree, &[0], 0.85);
    assert_uncertainty(&tree, &[0, 0], 0.16);
    assert_uncertainty(&tree, &[0, 1], 0.48);
}

#[test]
fn reroot_resets_only_the_new_roots_incoming_uncertainty() {
    let (mut tree, _) = uncertainty_fixture();
    let mv = tree.root.edges[0].mv;
    tree.reroot(&[mv]).unwrap();
    assert_uncertainty(&tree, &[], 0.0);
    assert_uncertainty(&tree, &[0], 0.16);
    assert_uncertainty(&tree, &[1], 0.24);
}

#[cfg(feature = "invariants")]
#[test]
fn validate_enforces_exact_uncertainty_bounds_at_root_and_children() {
    let actions = moves();
    let mut tree = Tree::new(&actions[..1], 1 << 20).unwrap();
    tree.evaluate(&[], &[0.0], 0.5).unwrap();
    let child = select(&mut tree);
    tree.create_child(
        &child.path,
        Child::Draw {
            value: 0.5,
            approximate: false,
        },
    )
    .unwrap();
    let child = select(&mut tree);
    tree.backup_leaf(&child.path).unwrap();
    assert_uncertainty(&tree, &child.path, 0.5);
    assert_eq!(tree.validate(), Ok(()));

    for value in [0.5 + f64::EPSILON, -0.01, f64::INFINITY, f64::NAN] {
        node_mut(&mut tree.root, &child.path)
            .unwrap()
            .value_uncertainty_sum = value;
        assert!(
            matches!(
                tree.validate(),
                Err(TreeViolation::ValueUncertainty { path, upper_bound, .. })
                    if path == child.path && upper_bound == 0.5
            ),
            "value={value}"
        );
    }
    node_mut(&mut tree.root, &child.path)
        .unwrap()
        .value_uncertainty_sum = 0.5;
    tree.root.value_uncertainty_sum = 0.01;
    assert!(matches!(
        tree.validate(),
        Err(TreeViolation::ValueUncertainty { path, upper_bound: 0.0, .. }) if path.is_empty()
    ));
}

fn proof(outcome: Outcome) -> Proof {
    Proof {
        outcome,
        distance: 0,
        repetition: false,
    }
}

fn expanded_child() -> (Tree, Vec<usize>) {
    let mut tree = tree();
    let path = select(&mut tree).path;
    tree.create_child(&path, Child::Pending(&moves())).unwrap();
    tree.evaluate(&path, &[0.0; 2], 0.25).unwrap();
    assert_eq!(tree.validate(), Ok(()));
    (tree, path)
}

fn draw_child() -> (Tree, Vec<usize>) {
    let mut tree = tree();
    let path = select(&mut tree).path;
    tree.create_child(
        &path,
        Child::Draw {
            value: 0.25,
            approximate: false,
        },
    )
    .unwrap();
    assert_eq!(tree.validate(), Ok(()));
    (tree, path)
}

#[test]
fn accepts_multiple_pending_collision_and_cancellation() {
    let mut tree = tree();
    let first = select(&mut tree);
    tree.create_child(&first.path, Child::Pending(&moves()))
        .unwrap();
    let second = select(&mut tree);
    assert_ne!(first.path, second.path);
    tree.create_child(&second.path, Child::Pending(&moves()))
        .unwrap();
    assert_eq!(tree.validate(), Ok(()));
    let collision = select(&mut tree);
    assert_eq!(collision.kind, LeafKind::Collision);
    let [index] = collision.path[..] else {
        panic!("expected a collision on a root edge");
    };
    assert_eq!(tree.root().edges[index].virtual_loss, 1);
    assert_eq!(tree.validate(), Ok(()));
    tree.cancel_leaf(&first.path).unwrap();
    assert_eq!(tree.validate(), Ok(()));
    tree.cancel_leaf(&second.path).unwrap();
    assert!(tree.root().edges.iter().all(|edge| edge.virtual_loss == 0));
    assert_eq!(tree.reroot(&[]), Ok(()));
}

#[test]
fn selecting_an_unevaluated_root_is_a_collision() {
    let mut tree = Tree::new(&moves(), 1 << 20).unwrap();
    let collision = select(&mut tree);
    assert_eq!(collision.kind, LeafKind::Collision);
    assert!(collision.path.is_empty());
    assert!(tree.root().edges.iter().all(|edge| edge.virtual_loss == 0));
    assert_eq!(tree.validate(), Ok(()));
}

#[test]
fn accepts_proven_draw_and_fixed_selection() {
    let mut tree = tree();
    let first = select(&mut tree);
    tree.create_child(&first.path, Child::Proven(proof(Outcome::Win)))
        .unwrap();
    assert_eq!(tree.validate(), Ok(()));
    let second = select(&mut tree);
    tree.create_child(
        &second.path,
        Child::Draw {
            value: 0.25,
            approximate: false,
        },
    )
    .unwrap();
    assert_eq!(tree.validate(), Ok(()));
    let fixed = select(&mut tree);
    assert_eq!(fixed.kind, LeafKind::Value(0.25));
    assert_eq!(tree.validate(), Ok(()));
    tree.backup_leaf(&fixed.path).unwrap();
    assert_eq!(tree.validate(), Ok(()));
}

#[test]
fn accepts_depth_leaf_reroot_and_empty_selection() {
    let mut tree = tree();
    tree.depth_limit = 1;
    let path = select(&mut tree).path;
    tree.create_child(&path, Child::Unexpanded).unwrap();
    tree.evaluate(&path, &[], 0.25).unwrap();
    let mv = tree.root.edges[path[0]].mv;
    tree.reroot(&[mv]).unwrap();
    let selection = select(&mut tree);
    assert!(selection.path.is_empty());
    assert_eq!(selection.kind, LeafKind::Value(0.25));
    assert_eq!(tree.validate(), Ok(()));
}

fn proven_parent() -> Tree {
    let mut tree = tree();
    for repetition in [false, true] {
        let path = select(&mut tree).path;
        tree.create_child(
            &path,
            Child::Proven(Proof {
                repetition,
                ..proof(Outcome::Win)
            }),
        )
        .unwrap();
    }
    assert_eq!(
        tree.root.state,
        NodeState::Proven(Proof {
            outcome: Outcome::Loss,
            distance: 1,
            repetition: true,
        })
    );
    assert_eq!(tree.validate(), Ok(()));
    tree
}

#[test]
fn approximate_child_prevents_proving_parent_loss_and_allows_sibling_exact_win() {
    for repetition in [false, true] {
        let mut unresolved = tree();
        let first = select(&mut unresolved).path;
        unresolved
            .create_child(
                &first,
                Child::Proven(Proof {
                    repetition,
                    ..proof(Outcome::Win)
                }),
            )
            .unwrap();
        let second = select(&mut unresolved).path;
        unresolved
            .create_child(&second, Child::ApproximateRepetition(Outcome::Win))
            .unwrap();
        assert_eq!(
            unresolved.root().state,
            NodeState::Expanded,
            "repetition={repetition}"
        );
        assert!(
            unresolved.root().has_approximate_result(),
            "repetition={repetition}"
        );
        assert_eq!(
            unresolved.visit_ranking_for_test().best_move(),
            Some(moves()[second[0]]),
            "repetition={repetition}"
        );
        assert_eq!(unresolved.validate(), Ok(()), "repetition={repetition}");
    }

    let mut proven_win = tree();
    let approx_path = select(&mut proven_win).path;
    proven_win
        .create_child(&approx_path, Child::ApproximateRepetition(Outcome::Win))
        .unwrap();
    assert_eq!(proven_win.root.state, NodeState::Expanded);
    let exact_path = [1 - approx_path[0]];
    let selected = select(&mut proven_win).path;
    assert_eq!(selected, exact_path);
    proven_win
        .create_child(&selected, Child::Proven(proof(Outcome::Loss)))
        .unwrap();
    assert_eq!(
        proven_win.root.state,
        NodeState::Proven(Proof {
            outcome: Outcome::Win,
            distance: 1,
            repetition: false,
        })
    );
    assert_eq!(
        proven_win.visit_ranking_for_test().best_move(),
        Some(moves()[exact_path[0]])
    );
    assert!(proven_win.root.has_approximate_result());
    assert_eq!(proven_win.validate(), Ok(()));
}

#[test]
fn accepts_pending_revisit_of_approximate_repetition_leaf_with_virtual_loss() {
    for (outcome, expected_leaf_value, expected_parent_sum) in
        [(Outcome::Loss, 0.0, 2.0), (Outcome::Win, 1.0, 0.0)]
    {
        let mut tree = Tree::new(&moves()[..1], 1 << 20).unwrap();
        tree.evaluate(&[], &[0.0], 0.5).unwrap();
        let first = select(&mut tree);
        tree.create_child(&first.path, Child::ApproximateRepetition(outcome))
            .unwrap();
        assert_eq!(tree.validate(), Ok(()));

        let revisit = select(&mut tree);
        assert_eq!(revisit.path, [0]);
        assert_eq!(revisit.kind, LeafKind::Value(expected_leaf_value));
        assert_eq!(tree.root.edges[0].virtual_loss, 1);
        assert_eq!(tree.validate(), Ok(()));

        tree.backup_leaf(&revisit.path).unwrap();
        assert_eq!(tree.root.edges[0].virtual_loss, 0);
        assert_eq!(tree.root.edges[0].visits, 2);
        assert_eq!(tree.root.edges[0].value_sum, expected_parent_sum);
        assert_eq!(tree.validate(), Ok(()));
    }
}

#[test]
fn accepts_gumbel_pending_selection() {
    let mut tree = tree();
    let rule = Gumbel::new(vec![0.0; 2], 4, 1.0).unwrap();
    let path = tree.select_leaf(SelectionRule::Gumbel(&rule)).unwrap().path;
    assert_eq!(tree.validate(), Ok(()));
    tree.create_child(&path, Child::Pending(&moves())).unwrap();
    assert_eq!(tree.validate(), Ok(()));
}

#[test]
fn accepts_rounding_after_one_thousand_fixed_leaf_visits() {
    let mut tree = Tree::new(&moves()[..1], 1 << 20).unwrap();
    tree.evaluate(&[], &[0.0], 0.5).unwrap();
    let path = select(&mut tree).path;
    tree.create_child(
        &path,
        Child::Draw {
            value: 1e-10,
            approximate: false,
        },
    )
    .unwrap();
    for _ in 1..1000 {
        let path = select(&mut tree).path;
        tree.backup_leaf(&path).unwrap();
    }
    assert_eq!(tree.root.edges[0].visits, 1000);
    assert_eq!(tree.validate(), Ok(()));
    // 1,000訪問の許容幅は1000(1000 + MAX_PLY)·2⁻⁵²。実際の加算順に依存せず誤差を与える。
    tree.root.edges[0].value_sum = 1000.0 * (1.0 - f64::from(1e-10_f32)) - 1e-10;
    assert_eq!(tree.validate(), Ok(()));
}

#[test]
fn rejects_condition1_edge_statistics() {
    let mut tree = tree();
    tree.root.edges[0].value_sum = f64::NAN;
    assert!(matches!(
        tree.validate(),
        Err(TreeViolation::EdgeStatistics {
            path, visits: 0, value_sum, child_state: None, ..
        }) if path == [0] && value_sum.is_nan()
    ));
}

#[test]
fn rejects_condition2_conservation() {
    let (mut tree, path) = expanded_child();
    // 根の未訪問の兄弟でなく、評価済みの子を選ぶ方策を与える。
    let mut logits = [-100.0; 2];
    logits[path[0]] = 100.0;
    tree.evaluate(&[], &logits, 0.5).unwrap();
    let grandchild = select(&mut tree).path;
    assert_eq!(grandchild.len(), 2);
    tree.create_child(&grandchild, Child::Proven(proof(Outcome::Loss)))
        .unwrap();
    assert_eq!(tree.validate(), Ok(()));
    // 子の確定後は条件3と4の対象外。N=2、A=B=1なのでWは1以下でなければならない。
    // W=1.5は条件1の0からNには収まるが、条件2だけを破る。
    tree.root.edges[path[0]].value_sum = 1.5;
    assert!(matches!(
        tree.validate(),
        Err(TreeViolation::Conservation {
            path: reported, visits: 2, value_sum: 1.5, child_visits: 1, child_value_sum: 1.0, ..
        }) if reported == path
    ));
}

#[test]
fn rejects_condition3_expanded_statistics() {
    let (mut tree, path) = expanded_child();
    tree.root.edges[path[0]].visits = 2;
    assert!(matches!(
        tree.validate(),
        Err(TreeViolation::ExpandedStatistics {
            path: reported, visits: 2, value_sum: 0.75, child_visits: 0, child_value_sum: 0.0,
            value: 0.25, ..
        }) if reported == path
    ));
}

#[test]
fn rejects_condition4_fixed_statistics() {
    let (mut tree, path) = draw_child();
    tree.root.edges[path[0]].value_sum = 0.5;
    assert!(matches!(
        tree.validate(),
        Err(TreeViolation::FixedStatistics {
            path: reported, visits: 1, value_sum: 0.5, value: 0.25, ..
        }) if reported == path
    ));
}

#[test]
fn rejects_condition5_virtual_loss() {
    let mut tree = tree();
    tree.root.edges[0].virtual_loss = 1;
    assert!(matches!(
        tree.validate(),
        Err(TreeViolation::VirtualLoss { path, actual: 1, expected: 0 }) if path == [0]
    ));
}

#[test]
fn rejects_condition6_invalid_endpoint() {
    let mut tree = tree();
    let rule = Gumbel::new(vec![0.0; 2], 4, 1.0).unwrap();
    tree.select_leaf(SelectionRule::Gumbel(&rule)).unwrap();
    tree.pending[0].path = Vec::new();
    assert_eq!(
        tree.validate(),
        Err(TreeViolation::PendingPath {
            path: vec![],
            reason: PendingPathReason::InvalidEndpoint,
            selections: 1,
            virtual_loss: false,
        })
    );
}

#[test]
fn rejects_condition6_duplicate_paths() {
    let mut tree = tree();
    let path = select(&mut tree).path;
    tree.pending.push(PendingSimulation {
        path: path.clone(),
        virtual_loss: true,
    });
    assert_eq!(
        tree.validate(),
        Err(TreeViolation::PendingPath {
            path,
            reason: PendingPathReason::DuplicatePath,
            selections: 2,
            virtual_loss: true,
        })
    );
}

#[test]
fn rejects_condition6_mixed_selection_rules() {
    let mut tree = tree();
    let first = select(&mut tree);
    select(&mut tree);
    tree.pending[0].virtual_loss = false;
    assert_eq!(
        tree.validate(),
        Err(TreeViolation::PendingPath {
            path: first.path,
            reason: PendingPathReason::NonExclusiveGumbel,
            selections: 2,
            virtual_loss: false,
        })
    );
}

#[test]
fn rejects_condition6_missing_edges_and_intermediate_children() {
    for (path, reason) in [
        (vec![2], PendingPathReason::MissingEdge),
        (vec![0, 0], PendingPathReason::MissingIntermediateChild),
    ] {
        let mut tree = tree();
        tree.pending.push(PendingSimulation {
            path: path.clone(),
            virtual_loss: true,
        });
        assert_eq!(
            tree.validate(),
            Err(TreeViolation::PendingPath {
                path,
                reason,
                selections: 1,
                virtual_loss: true,
            })
        );
    }
}

#[test]
fn rejects_condition7_memory() {
    let mut tree = tree();
    let expected_bytes = size_of::<Node>() + 2 * size_of::<Edge>();
    tree.used_bytes += 1;
    assert_eq!(
        tree.validate(),
        Err(TreeViolation::Memory {
            path: vec![],
            used_bytes: expected_bytes + 1,
            expected_bytes,
            capacity_bytes: tree.capacity_bytes(),
        })
    );
}

#[test]
fn rejects_condition8_evaluation() {
    let mut tree = tree();
    tree.root.value = None;
    assert!(matches!(
        tree.validate(),
        Err(TreeViolation::Evaluation {
            path, state: NodeState::Expanded, value: None, policy: None, logit: None, ..
        }) if path.is_empty()
    ));
}

#[test]
fn rejects_condition4_wrong_sign_backup_for_approximate_repetition_leaf() {
    for (outcome, wrong_sum, expected_leaf_value) in
        [(Outcome::Win, 1.0, 1.0), (Outcome::Loss, 0.0, 0.0)]
    {
        let mut tree = tree();
        let path = select(&mut tree).path;
        tree.create_child(&path, Child::ApproximateRepetition(outcome))
            .unwrap();
        assert_eq!(tree.validate(), Ok(()));
        tree.root.edges[path[0]].value_sum = wrong_sum;
        assert!(matches!(
            tree.validate(),
            Err(TreeViolation::FixedStatistics {
                path: reported,
                visits: 1,
                value_sum,
                value,
                ..
            }) if reported == path && value_sum == wrong_sum && value == expected_leaf_value
        ));
    }
}

#[test]
fn rejects_approximate_repetition_leaf_with_network_value_or_outgoing_edges() {
    let mut with_value = tree();
    let path = select(&mut with_value).path;
    with_value
        .create_child(&path, Child::ApproximateRepetition(Outcome::Loss))
        .unwrap();
    with_value.root.edges[path[0]].child.as_mut().unwrap().value = Some(0.5);
    assert!(matches!(
        with_value.validate(),
        Err(TreeViolation::Evaluation {
            path: reported,
            state: NodeState::ApproximateRepetition(Outcome::Loss),
            value: Some(0.5),
            ..
        }) if reported == path
    ));

    let (mut with_edges, edge_path) = expanded_child();
    {
        let child = with_edges.root.edges[edge_path[0]].child.as_mut().unwrap();
        child.value = None;
        child.state = NodeState::ApproximateRepetition(Outcome::Win);
    }
    with_edges.root.edges[edge_path[0]].value_sum = 0.0;
    assert!(matches!(
        with_edges.validate(),
        Err(TreeViolation::Evaluation {
            path: reported,
            state: NodeState::ApproximateRepetition(Outcome::Win),
            value: None,
            ..
        }) if reported == edge_path
    ));
}

#[test]
fn rejects_condition9_proof() {
    let mut tree = proven_parent();
    let state = Proof {
        distance: 1,
        ..proof(Outcome::Loss)
    };
    tree.root.state = NodeState::Proven(state);
    assert_eq!(
        tree.validate(),
        Err(TreeViolation::Proof {
            path: vec![],
            state: NodeState::Proven(state),
            expected: Some(Proof {
                repetition: true,
                ..state
            }),
        })
    );

    let mut approx_tree = super::tests::tree();
    let first = select(&mut approx_tree).path;
    approx_tree
        .create_child(&first, Child::Proven(proof(Outcome::Win)))
        .unwrap();
    let second = select(&mut approx_tree).path;
    approx_tree
        .create_child(&second, Child::ApproximateRepetition(Outcome::Win))
        .unwrap();
    let forged = Proof {
        distance: 1,
        repetition: true,
        ..proof(Outcome::Loss)
    };
    approx_tree.root.state = NodeState::Proven(forged);
    assert_eq!(
        approx_tree.validate(),
        Err(TreeViolation::Proof {
            path: vec![],
            state: NodeState::Proven(forged),
            expected: None,
        })
    );
}

#[test]
fn rejects_condition10_depth() {
    let (mut tree, path) = expanded_child();
    tree.depth_limit = 0;
    assert_eq!(
        tree.validate(),
        Err(TreeViolation::Depth {
            path,
            depth: 1,
            depth_limit: 0,
            proof_distance: None,
            max_ply: MAX_PLY
        })
    );
}

#[test]
fn rejects_condition10_proof_distance() {
    let mut root_proof = proven_parent();
    root_proof.root.state = NodeState::Proven(Proof {
        distance: MAX_PLY + 1,
        ..proof(Outcome::Loss)
    });
    assert_eq!(
        root_proof.validate(),
        Err(TreeViolation::Depth {
            path: vec![],
            depth: 0,
            depth_limit: MAX_PLY,
            proof_distance: Some(MAX_PLY + 1),
            max_ply: MAX_PLY,
        })
    );

    let mut tree = tree();
    let path = select(&mut tree).path;
    tree.create_child(
        &path,
        Child::Proven(Proof {
            distance: MAX_PLY - 1,
            ..proof(Outcome::Win)
        }),
    )
    .unwrap();
    assert_eq!(tree.validate(), Ok(()));

    tree.root.edges[path[0]].child.as_mut().unwrap().state = NodeState::Proven(Proof {
        distance: MAX_PLY,
        ..proof(Outcome::Win)
    });
    assert_eq!(
        tree.validate(),
        Err(TreeViolation::Depth {
            path,
            depth: 1,
            depth_limit: MAX_PLY,
            proof_distance: Some(MAX_PLY),
            max_ply: MAX_PLY,
        })
    );
}

#[test]
fn value_sum_tolerance_accepts_inside_and_rejects_outside() {
    // 条件4のN=1。初回逆伝播は親側の1 - 1/4 = 3/4。
    let width = (1.0 + f64::from(MAX_PLY)) * 2.0_f64.powi(-52);
    for (factor, accepted) in [(0.5, true), (2.0, false)] {
        let (mut tree, path) = draw_child();
        tree.root.edges[path[0]].value_sum = 0.75 + factor * width;
        if accepted {
            assert_eq!(tree.validate(), Ok(()));
        } else {
            assert!(matches!(
                tree.validate(),
                Err(TreeViolation::FixedStatistics { .. })
            ));
        }
    }
}

#[test]
fn policy_sum_tolerance_accepts_inside_and_rejects_outside() {
    // 条件8のn=2。各方策は0から1を保ち、和だけを変える。
    let width = (2.0 + 2.0) * 2.0_f64.powi(-23);
    for (factor, accepted) in [(0.5, true), (2.0, false)] {
        let mut tree = tree();
        tree.root.edges[0].policy = (0.5 + factor * width) as f32;
        if accepted {
            assert_eq!(tree.validate(), Ok(()));
        } else {
            assert!(matches!(
                tree.validate(),
                Err(TreeViolation::Evaluation { .. })
            ));
        }
    }
}

#[test]
#[should_panic(expected = "virtual loss underflow")]
fn cancellation_checks_virtual_loss_before_subtraction() {
    let mut tree = tree();
    let path = select(&mut tree).path;
    tree.root.edges[path[0]].virtual_loss = 0;
    tree.cancel_leaf(&path).unwrap();
}

#[test]
#[should_panic(expected = "virtual loss underflow")]
fn backup_checks_virtual_loss_before_subtraction() {
    let mut tree = tree();
    let path = select(&mut tree).path;
    tree.root.edges[path[0]].virtual_loss = 0;
    tree.create_child(
        &path,
        Child::Draw {
            value: 0.5,
            approximate: false,
        },
    )
    .unwrap();
}

#[test]
#[should_panic(expected = "MCTS condition 1")]
fn reroot_checks_discarded_edges_before_detaching() {
    let (mut tree, path) = expanded_child();
    let mv = tree.root.edges[path[0]].mv;
    tree.root.edges[1 - path[0]].value_sum = f64::NAN;
    tree.reroot(&[mv]).unwrap();
}

impl Tree {
    pub(in crate::search::mcts) fn with_test_root(root: Node) -> Self {
        let used_bytes = root.subtree_bytes();
        Self {
            root: Box::new(root),
            capacity_bytes: 1 << 20,
            used_bytes,
            pending: Vec::new(),
            depth_limit: MAX_PLY,
        }
    }

    pub(in crate::search::mcts) fn corrupt_unvisited_edge_for_test(&mut self) {
        // 根の再評価はlogitと方策だけを更新する。nodes 1ならこの統計は訪問されない。
        self.root.edges[0].value_sum = f64::NAN;
    }
}

mod multipv;
