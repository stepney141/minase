use super::*;
use crate::{
    nnue::simple::{self, Parameter::*},
    test_support::TempDir,
};
use minase_core::{
    Color::{Black, White},
    PieceCode,
    PieceKind::{CrownPrince, King, Pawn},
    test_util::{position, sq},
};

fn write_network(path: &Path, weights: &simple::Parameters) {
    let scale = simple::Scale::new(1016.0).unwrap();
    std::fs::write(path, simple::export(weights, scale).unwrap()).unwrap();
}

#[test]
fn integer_removals_compare_deltas_in_the_original_perspective() {
    let pawns = [sq(2, 4), sq(4, 6)];
    let board = position(
        White,
        &[
            (sq(0, 0), Black, King),
            (sq(11, 11), White, King),
            (pawns[0], Black, Pawn),
            (pawns[1], Black, Pawn),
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
    let dir = TempDir::new();
    let path = dir.join("simple.bin");
    write_network(&path, &weights);

    // The aggregate does not expose the square or the magnitude of the v0 difference.
    let (removals, terminal) =
        integer_removals(&IntegerNetwork::read(&path).unwrap(), &board, Black).unwrap();
    assert_eq!(terminal, 0);
    assert_eq!(removals.len(), 2);
    let by_square: BTreeMap<_, _> = removals
        .into_iter()
        .map(|removal| (removal.square, (removal.delta, removal.reference)))
        .collect();
    assert_eq!(
        by_square,
        BTreeMap::from(pawns.map(|square| (square, (-32, -100))))
    );

    // Invert the output coefficient so each own-pawn removal reverses the v0 sign.
    weights[L3Weights][0] = -1.0;
    write_network(&path, &weights);
    for (sample, count, mean) in [
        ((board.clone(), Black), 2, Some(32.0)),
        ((board, White), 0, None),
    ] {
        let perspective = sample.1;
        let report = measure_removal_sign(&path, &[sample]).unwrap();
        assert_eq!(report.removals, 2, "{perspective:?}");
        assert_eq!(report.terminal_removal_count, 0, "{perspective:?}");
        let reversals = serde_json::to_value(report.reversals).unwrap();
        assert_eq!(reversals["count"], count, "{perspective:?}");
        assert_eq!(
            reversals["mean_absolute_cp"],
            serde_json::json!(mean),
            "{perspective:?}"
        );
    }
}

#[test]
fn integer_removals_count_terminal_prince_removal_without_evaluating() {
    let pawn = sq(2, 4);
    let prince = sq(0, 0);
    let board = |with_pawn| {
        let mut builder = PositionBuilder::new(Black);
        builder
            .put(prince, PieceCode::new_promoted(Black, CrownPrince).unwrap())
            .unwrap();
        builder
            .put(sq(11, 11), PieceCode::new(White, King).unwrap())
            .unwrap();
        if with_pawn {
            builder
                .put(pawn, PieceCode::new(Black, Pawn).unwrap())
                .unwrap();
        }
        builder.finish().unwrap()
    };
    let dir = TempDir::new();
    let path = dir.join("simple.bin");
    write_network(&path, &simple::Parameters::zeros(2).unwrap());

    let with_pawn = board(true);
    let (removals, terminal) =
        integer_removals(&IntegerNetwork::read(&path).unwrap(), &with_pawn, Black).unwrap();
    assert_eq!(terminal, 1);
    let [removal] = &removals[..] else {
        panic!("the terminal prince removal is not scored")
    };
    assert_eq!(removal.square, pawn);

    let report = measure_removal_sign(&path, &[(with_pawn, Black)]).unwrap();
    assert_eq!(report.removals, 1);
    assert_eq!(report.terminal_removal_count, 1);
    let result = measure_removal_sign(&path, &[(board(false), Black)]);
    assert!(
        result.is_err(),
        "only a terminal removal is possible: {result:?}"
    );
}
