use std::io::Cursor;

use minase_core::notation::{sfen, usi};

use super::{Key, RULES, read_replies};

const PLAIN: &str = "K11/12/12/12/12/12/12/12/12/12/12/11k w - 1 -";
const AFTER_LION_CAPTURE: &str = "K11/12/12/12/12/12/12/12/12/12/12/11k w 2b 1 -";

#[test]
fn reply_dump_keeps_same_board_with_distinct_lion_capture_state() {
    let source = format!(
        "{PLAIN}\t1l1k\n{AFTER_LION_CAPTURE}\t1l2l\n# replies=2 missing=1 visits=12 stop=None\n"
    );
    let (replies, _) = read_replies(Cursor::new(source)).unwrap();
    let key_and_move = |text, mv| {
        let position = sfen::parse_extended_sfen(text, RULES.moves)
            .unwrap()
            .restore_position()
            .unwrap();
        (
            Key::from_position(&position),
            usi::parse(&position, mv).unwrap(),
        )
    };
    let (plain, first) = key_and_move(PLAIN, "1l1k");
    let (with_capture, second) = key_and_move(AFTER_LION_CAPTURE, "1l2l");
    assert_eq!(replies.get(&plain), Some(&first));
    assert_eq!(replies.get(&with_capture), Some(&second));
}

#[test]
fn reply_dump_rejects_conflicting_rows_despite_distinct_move_numbers() {
    let other_number = PLAIN.replace(" 1 -", " 53 -");
    let source =
        format!("{PLAIN}\t1l1k\n{other_number}\t1l2l\n# replies=2 missing=0 visits=5 stop=None\n");
    let error = read_replies(Cursor::new(source)).err().unwrap();
    assert_eq!(
        error.to_string(),
        "duplicate reply for one position at row 2"
    );
}

#[test]
fn reply_dump_rejects_a_map_without_its_footer() {
    let source = format!("{PLAIN}\t1l1k\n");
    let error = read_replies(Cursor::new(source)).err().unwrap();
    assert_eq!(error.to_string(), "missing reply dump footer");
}
