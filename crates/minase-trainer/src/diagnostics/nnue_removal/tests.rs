use super::*;
use crate::nnue::simple::{self, Parameter::*};
use minase_core::{
    Color::{Black, White},
    PieceCode,
    PieceKind::{CrownPrince, King, Pawn},
    test_util::{position, sq},
};

fn network(weights: &simple::Parameters) -> IntegerNetwork {
    let scale = simple::Scale::new(1016.0).unwrap();
    IntegerNetwork::decode(&simple::export(weights, scale).unwrap()).unwrap()
}

#[test]
fn integer_removals_compare_deltas_in_the_original_perspective() {
    let pawn = sq(2, 4);
    let board = position(
        White,
        &[
            (sq(0, 0), Black, King),
            (sq(11, 11), White, King),
            (pawn, Black, Pawn),
        ],
    );
    let mut weights = simple::Parameters::zeros(2).unwrap();
    // Only the us half can reach the output. Its own-pawn virtual row
    // contributes 4 integer units; unit dense weights and divisor 8 give 32 cp.
    for row in 28 * 144..29 * 144 {
        weights[FtVirtual][row * 2] = 1.0 / 32.0;
    }
    for p in [L1Weights, L2Weights, L3Weights] {
        weights[p][0] = 1.0;
    }
    let (removals, terminal) = integer_removals(&network(&weights), &board, Black).unwrap();
    assert_eq!(terminal, 0);
    let [removal] = &removals[..] else {
        panic!("only the pawn is removable")
    };
    assert_eq!(
        (removal.square, removal.delta, removal.reference),
        (
            pawn,
            -32,
            -piece_value(PieceCode::new(Black, Pawn).unwrap())
        )
    );
}

#[test]
fn integer_removals_count_terminal_prince_removal_without_evaluating() {
    let pawn = sq(2, 4);
    let prince = sq(0, 0);
    let mut builder = PositionBuilder::new(Black);
    builder
        .put(prince, PieceCode::new_promoted(Black, CrownPrince).unwrap())
        .unwrap();
    builder
        .put(sq(11, 11), PieceCode::new(White, King).unwrap())
        .unwrap();
    builder
        .put(pawn, PieceCode::new(Black, Pawn).unwrap())
        .unwrap();
    let board = builder.finish().unwrap();
    let (removals, terminal) = integer_removals(
        &network(&simple::Parameters::zeros(2).unwrap()),
        &board,
        Black,
    )
    .unwrap();
    assert_eq!(terminal, 1);
    let [removal] = &removals[..] else {
        panic!("the terminal prince removal is not scored")
    };
    assert_eq!(removal.square, pawn);
}
