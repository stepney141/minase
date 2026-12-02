//! 公開ビルダーによる駒の配置の試験。

use crate::board::Square;
use crate::piece::{Color, PieceCode, PieceKind};
use crate::position::{PositionBuildError, PositionBuilder};
use crate::test_util::{position, sq};

// PositionBuilder::putとfinishの契約を、全144升×全盤上駒コードで検査する。
#[test]
fn builder_places_any_piece_on_any_square() {
    let mut codes = Vec::new();
    for color in Color::ALL {
        for kind in PieceKind::ALL {
            if let Some(piece) = PieceCode::new(color, kind) {
                codes.push(piece);
            }
            if let Some(promoted) = PieceCode::new_promoted(color, kind) {
                codes.push(promoted);
            }
        }
    }

    for square in Square::all() {
        for &code in &codes {
            let mut builder = PositionBuilder::new(Color::Black);
            builder
                .put(square, code)
                .unwrap_or_else(|error| panic!("{square:?} {code:?}: {error:?}"));
            let position = builder
                .finish()
                .unwrap_or_else(|error| panic!("{square:?} {code:?}: {error:?}"));
            assert_eq!(position.piece_at(square), Some(code), "{square:?} {code:?}");
            assert_eq!(position.occupied().popcount(), 1, "{square:?} {code:?}");
            assert!(position.occupied().contains(square), "{square:?} {code:?}");
            assert_eq!(position.side_to_move(), Color::Black, "{square:?} {code:?}");
        }
    }

    // 既に駒がある升への二重配置と、空升・番兵コードの配置は拒否され状態を変えない。
    let square = sq(4, 4);
    let black_king = PieceCode::new(Color::Black, PieceKind::King).unwrap();
    let white_king = PieceCode::new(Color::White, PieceKind::King).unwrap();
    let expected = position(Color::Black, &[(square, Color::Black, PieceKind::King)]);
    for (target, piece, error) in [
        (
            square,
            white_king,
            PositionBuildError::SquareOccupied { square },
        ),
        (
            sq(5, 5),
            PieceCode::EMPTY,
            PositionBuildError::EmptyOrWallPiece,
        ),
        (
            sq(5, 5),
            PieceCode::WALL,
            PositionBuildError::EmptyOrWallPiece,
        ),
    ] {
        let mut builder = PositionBuilder::new(Color::Black);
        builder.put(square, black_king).unwrap();
        assert_eq!(
            builder.put(target, piece),
            Err(error),
            "{target:?} {piece:?}"
        );
        assert_eq!(builder.finish().unwrap(), expected, "{target:?} {piece:?}");
    }
}
