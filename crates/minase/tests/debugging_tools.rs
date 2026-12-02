//! デバッグ表示からperftへ局面を受け渡す契約を検査する。

use std::io::{Cursor, Write};
use std::process::{Command, Output, Stdio};

use minase::protocol::{Protocol, UsiProtocol};
use sha2::{Digest, Sha256};

const NETWORK: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/nets/test-layer-stack.bin");

fn usi_session(input: &str) -> Output {
    let mut child = Command::new(env!("CARGO_BIN_EXE_minase"))
        .args(["--protocol", "usi"])
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .unwrap();
    child
        .stdin
        .take()
        .unwrap()
        .write_all(input.as_bytes())
        .unwrap();
    child.wait_with_output().unwrap()
}

/// debugging-tools.md「perftの規則と拡張SFEN」: dから渡した局面を元の合法手と照合する。
#[test]
fn perft_accepts_d_output_with_lion_and_deferred_promotion() {
    let rules = "L1,L2,P1,R1,E2";
    let mut protocol = UsiProtocol::new();
    let mut output = Vec::new();
    use minase_core::notation::sfen::{SetupPosition, to_extended_sfen};
    use minase_core::notation::usi;
    use minase_core::rules::RuleCode::{E2, L1, L2, P1, R1};
    use minase_core::test_util::{position_from_codes, sq};
    use minase_core::{
        Color::{Black, White},
        MoveGenerator, PieceCode,
        PieceKind::*,
        PositionBuilder, Rules, Square,
    };
    let pos = position_from_codes(
        Black,
        &[
            (sq(0, 11), PieceCode::new(White, King).unwrap()),
            (sq(11, 0), PieceCode::new(Black, King).unwrap()),
            (sq(4, 9), PieceCode::new(Black, Pawn).unwrap()),
            (sq(9, 7), PieceCode::new(White, GoldGeneral).unwrap()),
            (sq(5, 6), PieceCode::new_promoted(White, Lion).unwrap()),
            (sq(9, 6), PieceCode::new(White, Lion).unwrap()),
            (sq(9, 4), PieceCode::new(Black, Rook).unwrap()),
        ],
    );
    let mut builder = PositionBuilder::new(Black);
    for square in Square::all() {
        if let Some(piece) = pos.piece_at(square) {
            builder.put(square, piece).unwrap();
        }
    }
    builder.mark_promotion_deferred(sq(4, 9)).unwrap();
    let setup = SetupPosition::new(builder.finish().unwrap(), Some(sq(5, 6)), 41).unwrap();
    let restored = setup.restore_position().unwrap();
    let generator = MoveGenerator::new(Rules::from_codes(&[L1, L2, P1, R1, E2]).unwrap().moves);
    let move_texts = |position| {
        let mut moves = Vec::new();
        generator.generate_moves(position, &mut moves);
        moves
            .into_iter()
            .map(|mv| usi::text_generated(position, mv))
            .collect::<std::collections::HashSet<_>>()
    };
    let expected = move_texts(&restored);
    // 第15条の先獅子と第30条P1の待機がそれぞれ独立に合法手を変える。
    assert!(!expected.contains("3h3f"));
    assert!(expected.contains("8c8b"));
    assert!(!expected.contains("8c8b+"));
    let mut without_lion = restored.clone();
    without_lion.set_lion_capture(None).unwrap();
    assert!(move_texts(&without_lion).contains("3h3f"));
    let without_deferred = SetupPosition::new(pos, Some(sq(5, 6)), 41).unwrap();
    assert!(move_texts(&without_deferred.restore_position().unwrap()).contains("8c8b+"));
    let input = format!("position sfen {}\nd\nmoves\n", to_extended_sfen(&setup));
    protocol
        .run(
            &mut Cursor::new(format!("setoption name RuleSet value {rules}\n{input}")),
            &mut output,
        )
        .unwrap();
    let output = String::from_utf8(output).unwrap();
    assert!(!output.contains("error:"), "{output}");
    let sfen = output
        .lines()
        .find_map(|line| line.strip_prefix("sfen "))
        .unwrap();
    let moves = output
        .lines()
        .find_map(|line| line.strip_prefix("moves "))
        .unwrap();
    assert_eq!(
        sfen,
        "k11/12/4P7/12/9g2/5+o3n2/12/9R2/12/12/12/11K b 7f 41 8c"
    );
    assert_eq!(
        moves
            .split_whitespace()
            .collect::<std::collections::HashSet<_>>(),
        expected.iter().map(String::as_str).collect()
    );

    let result = usi_session(&format!(
        "perft 1\nsetoption name RuleSet value {rules}\nposition sfen {sfen}\nperft 1\nquit\n"
    ));
    assert!(
        result.status.success(),
        "{}",
        String::from_utf8_lossy(&result.stderr)
    );
    let stdout = String::from_utf8(result.stdout).unwrap();
    let mut lines = stdout.lines();
    assert_eq!(
        lines.next(),
        Some("info string error: required option RuleSet is not set")
    );
    assert_eq!(
        lines.next().unwrap(),
        format!("info string perft(1): {}", expected.len())
    );
    assert_eq!(stdout.lines().last(), Some("info string end"));
}

/// benchはネットの準備後に対局の初期化なしで成功し、終了コードと終端行の両方を返す。
#[test]
fn bench_succeeds_as_a_usi_command() {
    let result = usi_session(concat!(
        "setoption name RuleSet value JCSA\nsetoption name EvalFile value ",
        env!("CARGO_MANIFEST_DIR"),
        "/nets/test-layer-stack.bin\nisready\nbench depth 1\nquit\n"
    ));
    assert_eq!(
        result.status.code(),
        Some(0),
        "{}",
        String::from_utf8_lossy(&result.stderr)
    );
    let stdout = String::from_utf8(result.stdout).unwrap();
    assert_eq!(stdout.lines().last(), Some("info string end"));
}

/// 実行時の失敗は終端行を出さず、後続のコマンドを処理せずに終了コード1を返す。
#[test]
fn diagnostic_runtime_failure_ends_the_process() {
    let result = usi_session(&format!(
        concat!(
            "setoption name RuleSet value JCSA\nsetoption name EvalFile value ",
            env!("CARGO_MANIFEST_DIR"),
            "/nets/test-layer-stack.bin\nisready\nbench depth 1 repetitions {}\nusi\nquit\n"
        ),
        usize::MAX
    ));
    assert_eq!(result.status.code(), Some(1));
    let stdout = String::from_utf8(result.stdout).unwrap();
    let lines: Vec<_> = stdout.lines().collect();
    let checksum = format!(
        "info string network_sha256 {:x}",
        Sha256::digest(std::fs::read(NETWORK).unwrap())
    );
    let [hash, ready, failure] = lines.as_slice() else {
        panic!("expected checksum, readyok and fatal error: {stdout}");
    };
    assert_eq!(*hash, checksum);
    assert_eq!(*ready, "readyok");
    assert!(
        failure.starts_with("info string error: bench allocation failed: "),
        "{stdout}"
    );
}
