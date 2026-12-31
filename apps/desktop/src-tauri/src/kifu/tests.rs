use super::*;
use serde_json::{Value, json};

const INITIAL: &str = "lfcsgekgscfl/a1b1txot1b1a/mvrhdqndhrvm/pppppppppppp/3i4i3/12/12/3I4I3/PPPPPPPPPPPP/MVRHDNQDHRVM/A1B1TOXT1B1A/LFCSGKEGSCFL b - 1 -";
const CAPTURE: &str = "12/12/12/5k6/12/12/5R6/12/12/12/12/K11 b - 1 -";

fn valid() -> Value {
    json!({
        "format": "minase-chu-kifu", "schema_version": 1,
        "rules": Rules::JCSA.to_string(), "start_sfen": INITIAL,
        "nodes": [{"parent": null, "usi": null}, {"parent": 0, "usi": "7i7h", "comment": "first", "elapsed_ms": 12},
                  {"parent": 0, "usi": "6i6h"}, {"parent": 1, "usi": "6d6e"}],
        "metadata": {"black": "A", "white": "B"},
        "bookmarks": [{"node": 3, "label": "variation"}]
    })
}

fn parse(value: &Value) -> Result<Kifu, KifuError> {
    Kifu::from_json(&value.to_string())
}

fn mate(sfen: &str, line: &[&str]) -> Value {
    json!({
        "rules": "lishogi+exhaustion:none".parse::<Rules>().unwrap().to_string(),
        "start_sfen": sfen, "mate_goal": "shortest", "mate_check": "all_royals",
        "mate_cook_extra_plies": 0, "result": "mate",
        "shortest": {"kind": "exact", "plies": line.len()}, "principal_line": line
    })
}

#[test]
fn branching_comments_evaluations_bookmarks_and_mate_round_trip() {
    let mut value = valid();
    value["nodes"][1]["evaluations"] = Value::Array(
        [
            json!({"kind": "cp", "value": 120}),
            json!({"kind": "mate", "sign": "+", "plies": 0}),
            json!({"kind": "mate", "sign": "-", "plies": 0}),
        ]
        .into_iter()
        .map(|score| {
            json!({
                "score": score, "bound": "exact", "perspective": "black",
                "depth": 1, "nodes": 8, "multipv": 1, "pv": ["6d6e"], "engine": "minase",
                "net_sha256": "1aae95c631a25800cd277b185be1f4a9547aea48511105ffd886c56ae74916b3"
            })
        })
        .collect(),
    );
    value["mate_records"] = json!([mate(&CAPTURE.replace("/K11", "/12"), &["7g7d"])]);
    let kifu = parse(&value).unwrap();
    let saved = kifu.to_json().unwrap();
    assert_eq!(Kifu::from_json(&saved).unwrap().to_json().unwrap(), saved);
    let saved: Value = serde_json::from_str(&saved).unwrap();
    assert_eq!(
        saved["nodes"][1]["evaluations"],
        value["nodes"][1]["evaluations"]
    );
    assert_eq!(saved["mate_records"][0]["principal_line"], json!(["7g7d"]));
}

#[test]
fn extended_start_round_trip() {
    let mut value = valid();
    value["rules"] = json!(
        "jcsa+promotion:one-move-recovery"
            .parse::<Rules>()
            .unwrap()
            .to_string()
    );
    value["start_sfen"] = json!("12/12/4S7/12/12/12/12/12/12/5s6/12/12 w 8c 4321 7j");
    value["nodes"] = json!([{"parent": null, "usi": null}]);
    value["bookmarks"] = json!([]);
    let saved: Value = serde_json::from_str(&parse(&value).unwrap().to_json().unwrap()).unwrap();
    assert_eq!(saved["start_sfen"], value["start_sfen"]);
}

#[test]
fn article_15_extended_start_restores_lion_capture_restriction() {
    let mut value = valid();
    let board = "k11/12/12/6R5/12/6n5/12/6r5/12/12/12/11K";
    value["start_sfen"] = json!(format!("{board} b - 1 -"));
    value["nodes"] = json!([{"parent": null, "usi": null}, {"parent": 0, "usi": "6d6f"}]);
    value["bookmarks"] = json!([]);
    assert!(parse(&value).is_ok());
    value["start_sfen"] = json!(format!("{board} b 12b 1 -"));
    assert!(matches!(parse(&value), Err(KifuError::IllegalMove(_))));
}

#[test]
fn rejects_invalid_schema_and_tree() {
    let check = |key: &str, replacement: Value| {
        let mut value = valid();
        value[key] = replacement;
        if key == "nodes" {
            value["bookmarks"] = json!([]);
        }
        parse(&value)
    };
    assert!(matches!(
        check("schema_version", json!(2)),
        Err(KifuError::SchemaVersion(2))
    ));
    assert!(matches!(
        check("rules", json!("JCSA")),
        Err(KifuError::NonCanonicalRules)
    ));
    assert!(matches!(
        check("rules", json!("L1+P1+R1+E1")),
        Err(KifuError::InvalidRules(_))
    ));
    assert!(matches!(
        check("start_sfen", json!(INITIAL.strip_suffix(" -").unwrap())),
        Err(KifuError::NonCanonicalSfen)
    ));
    assert!(matches!(
        check("nodes", json!([])),
        Err(KifuError::EmptyNodes)
    ));
    assert!(matches!(
        check(
            "nodes",
            json!([{"parent": null, "usi": null}, {"parent": 1, "usi": "7i7h"}])
        ),
        Err(KifuError::Node(1))
    ));
    assert!(matches!(
        check(
            "nodes",
            json!([{"parent": null, "usi": null}, {"parent": 0, "usi": "7i7h"}, {"parent": 0, "usi": "7i7h"}])
        ),
        Err(KifuError::DuplicateBranch(2))
    ));
    assert!(matches!(
        check(
            "nodes",
            json!([{"parent": null, "usi": null}, {"parent": 0, "usi": "7i7a"}])
        ),
        Err(KifuError::IllegalMove(_))
    ));
    assert!(matches!(
        check("bookmarks", json!([{"node": 4, "label": "bad"}])),
        Err(KifuError::Bookmark(4))
    ));
    let mut value = valid();
    value["schema_version"] = json!(2);
    value["future_field"] = json!(true);
    assert!(matches!(parse(&value), Err(KifuError::SchemaVersion(2))));
    value["format"] = json!("future-format");
    assert!(matches!(parse(&value), Err(KifuError::Format)));
    value["format"] = json!("minase-chu-kifu");
    value["schema_version"] = json!(1);
    assert!(matches!(parse(&value), Err(KifuError::Json(_))));
    let mut value = valid();
    value["nodes"][1]["unknown"] = json!(true);
    assert!(matches!(parse(&value), Err(KifuError::Json(_))));
}

#[test]
fn rejects_terminal_children_and_illegal_mate_moves() {
    let mut value = valid();
    value["rules"] = json!(
        "lishogi+exhaustion:none"
            .parse::<Rules>()
            .unwrap()
            .to_string()
    );
    value["start_sfen"] = json!(CAPTURE);
    value["nodes"] = json!([{"parent": null, "usi": null}, {"parent": 0, "usi": "7g7d"}, {"parent": 1, "usi": "1a1b"}]);
    value["bookmarks"] = json!([]);
    assert!(matches!(parse(&value), Err(KifuError::Terminal)));
    let mut value = valid();
    value["mate_records"] = json!([mate(CAPTURE, &["7g8a"])]);
    assert!(matches!(parse(&value), Err(KifuError::IllegalMove(_))));
}

#[test]
fn rejects_mate_recurrence_from_diagram() {
    let mut value = valid();
    let diagram = "5k6/12/6R5/12/12/12/12/12/12/12/12/11K b - 1 -";
    value["mate_records"] = json!([mate(diagram, &["6c7c", "7a6a", "7c6c", "6a7a"])]);
    assert!(matches!(parse(&value), Err(KifuError::MateRecurrence(4))));
}

#[test]
fn rejects_noncanonical_move_and_invalid_root() {
    let mut value = valid();
    value["nodes"][1]["usi"] = json!("7i7h=");
    assert!(matches!(parse(&value), Err(KifuError::NonCanonicalMove(_))));

    let mut value = valid();
    value["nodes"][0]["elapsed_ms"] = json!(0);
    assert!(matches!(parse(&value), Err(KifuError::Root)));

    let mut value = valid();
    value["rules"] = json!("JCSA");
    assert!(matches!(parse(&value), Err(KifuError::NonCanonicalRules)));
    value["rules"] = json!("L1+P1+R1+E1");
    assert!(matches!(parse(&value), Err(KifuError::InvalidRules(_))));
}

#[test]
fn rejects_game_history_repetition_under_forbid_any() {
    let mut value = valid();
    value["rules"] = json!(Rules::HACHU.to_string());
    value["start_sfen"] = json!("k11/12/12/12/12/12/12/12/12/12/12/11K b - 1 -");
    value["nodes"] = json!([
        {"parent": null, "usi": null},
        {"parent": 0, "usi": "1l2l"},
        {"parent": 1, "usi": "12a11a"},
        {"parent": 2, "usi": "2l1l"},
        {"parent": 3, "usi": "11a12a"}
    ]);
    value["bookmarks"] = json!([]);
    assert!(matches!(
        parse(&value),
        Err(KifuError::Game(GameError::IllegalMove {
            cause: minase_core::IllegalMoveCause::Repetition,
            ..
        }))
    ));
}

#[test]
fn rejects_mate_without_defending_royal_or_attacker_win() {
    let mut value = valid();
    value["mate_records"] = json!([mate(&CAPTURE.replace("5k6", "12"), &["7g7d"])]);
    assert!(matches!(parse(&value), Err(KifuError::MateRoyals)));
    value["mate_records"] = json!([mate(CAPTURE, &["7g7e"])]);
    assert!(matches!(parse(&value), Err(KifuError::MateResult)));
}

#[test]
fn article_35_rejects_attacking_move_without_check() {
    let mut value = valid();
    value["mate_records"] = json!([mate(CAPTURE, &["7g8g"])]);
    assert!(matches!(parse(&value), Err(KifuError::MateCheck)));
}

#[test]
fn checks_mate_goal_and_shortest_combination() {
    let mut value = valid();
    for (goal, shortest) in [
        ("any", json!({"kind":"exact","plies":1})),
        ("any", json!({"kind":"upper_bound","plies":1})),
        ("shortest", json!({"kind":"not_requested"})),
        ("examine", json!({"kind":"not_requested"})),
        ("shortest", json!({"kind":"exact","plies":2})),
    ] {
        let mut record = mate(CAPTURE, &["7g7d"]);
        record["mate_goal"] = json!(goal);
        record["shortest"] = shortest;
        value["mate_records"] = json!([record]);
        assert!(
            matches!(parse(&value), Err(KifuError::MateResult)),
            "{goal}"
        );
    }
    let mut record = mate(CAPTURE, &["7g7d"]);
    record["mate_goal"] = json!("any");
    record["shortest"] = json!({"kind":"not_requested"});
    value["mate_records"] = json!([record]);
    assert!(parse(&value).is_ok());
}

#[test]
fn checks_pv_usi_syntax() {
    let mut value = valid();
    value["nodes"][0]["evaluations"] = json!([{
        "score": {"kind": "cp", "value": 0}, "bound": "exact", "perspective": "black",
        "depth": 1, "nodes": 1, "multipv": 1, "pv": ["12l11k", "1a2b1a+"], "engine": "minase"
    }]);
    assert!(parse(&value).is_ok());
    for mv in [
        "", "7i", "7i7i", "13a1a", "1m2a", "01a2a", "７i7h", "7i7h=", "7i7h?", "7i+7h", "7i7h7g7f",
        "7i7h++",
    ] {
        value["nodes"][0]["evaluations"][0]["pv"] = json!([mv]);
        assert!(
            matches!(parse(&value), Err(KifuError::EvaluationPv(_))),
            "{mv}"
        );
    }
}

#[test]
fn mate_notes_include_initial_and_later_branches_and_continuations() {
    let mut value = valid();
    let mut record = mate(CAPTURE, &["7g7d"]);
    record["mate_goal"] = json!("examine");
    record["mate_notes"] = json!([{
        "ply": 0, "alternative": "7g7e", "continuation": ["7d7c", "7e7c"],
        "kind": "longer_cook", "plies": 2
    }]);
    value["mate_records"] = json!([record]);
    let saved = parse(&value).unwrap().to_json().unwrap();
    assert_eq!(Kifu::from_json(&saved).unwrap().to_json().unwrap(), saved);
    let saved: Value = serde_json::from_str(&saved).unwrap();
    assert_eq!(saved["mate_records"][0]["mate_notes"], record["mate_notes"]);

    let mut record = mate(CAPTURE, &["7g7e", "7d7c", "7e7c"]);
    record["mate_notes"] = json!([{
        "ply": 1, "alternative": "7d8d", "kind": "variation",
        "merge": "unknown", "explored": false
    }]);
    value["mate_records"] = json!([record]);
    assert!(parse(&value).is_ok());
}

#[test]
fn mate_note_rejects_out_of_range_ply_and_invalid_branch_moves() {
    let mut value = valid();
    let mut record = mate(CAPTURE, &["7g7d"]);
    let note = json!({"ply": 0, "alternative": "7g7e", "kind": "longer_cook", "plies": 2});
    record["mate_notes"] = json!([note]);
    value["mate_records"] = json!([record]);
    let note = &mut value["mate_records"][0]["mate_notes"][0];
    note["ply"] = json!(1);
    assert!(matches!(parse(&value), Err(KifuError::MateNote)));
    let note = &mut value["mate_records"][0]["mate_notes"][0];
    note["ply"] = json!(0);
    note["continuation"] = json!(["7d7a"]);
    assert!(matches!(parse(&value), Err(KifuError::IllegalMove(_))));
    let note = &mut value["mate_records"][0]["mate_notes"][0];
    note["continuation"] = json!([]);
    note["alternative"] = json!("7g8g");
    assert!(matches!(parse(&value), Err(KifuError::MateCheck)));
    value["mate_records"][0]["mate_notes"][0]["alternative"] = json!("7g8a");
    assert!(matches!(parse(&value), Err(KifuError::IllegalMove(_))));
    value["mate_records"][0]["mate_notes"][0]["alternative"] = json!("7g7e=");
    assert!(matches!(parse(&value), Err(KifuError::NonCanonicalMove(_))));
}

#[test]
fn rejects_mate_note_continuation_recurrence() {
    let mut value = valid();
    let diagram = "5k6/12/6R5/12/12/12/12/12/12/12/12/11K b - 1 -";
    let mut record = mate(diagram, &["6c7c"]);
    record["mate_notes"] = json!([{
        "ply": 0, "alternative": "6c7c", "continuation": ["7a6a", "7c6c", "6a7a"],
        "kind": "longer_cook", "plies": 3
    }]);
    value["mate_records"] = json!([record]);
    assert!(matches!(parse(&value), Err(KifuError::MateRecurrence(4))));
}

#[test]
fn mate_note_kinds_preserve_protocol_details() {
    for details in [
        json!({"kind": "variation", "merge": 2, "explored": true}),
        json!({"kind": "final_reply_variation", "merge": "unknown", "explored": false, "escaping": true}),
        json!({"kind": "cook", "merge": "none", "explored": true}),
        json!({"kind": "non_limiting", "merge": 2, "explored": false}),
        json!({"kind": "same_length_attack", "merge": "unknown", "explored": false}),
        json!({"kind": "final_move_cook"}),
        json!({"kind": "longer_cook", "plies": 4}),
        json!({"kind": "undecided", "scope": "longer", "reason": "max_ply"}),
    ] {
        let mut note = json!({"ply": 0, "alternative": "7g7e", "continuation": []});
        note.as_object_mut()
            .unwrap()
            .extend(details.as_object().unwrap().clone());
        let parsed: MateNote = serde_json::from_value(note.clone()).unwrap();
        assert_eq!(serde_json::to_value(parsed).unwrap(), note);
        note["unknown"] = json!(true);
        assert!(serde_json::from_value::<MateNote>(note).is_err());
    }
}

#[test]
fn checks_metadata_types() {
    let mut value = valid();
    value["metadata"]["played_at_ms"] = json!(123);
    value["metadata"]["result"] = json!("black_win");
    let saved: Value = serde_json::from_str(&parse(&value).unwrap().to_json().unwrap()).unwrap();
    assert_eq!(saved["metadata"]["played_at_ms"], json!(123));
    assert_eq!(saved["metadata"]["result"], json!("black_win"));
    value["metadata"]["played_at_ms"] = json!(-1);
    assert!(matches!(parse(&value), Err(KifuError::Json(_))));
    value["metadata"]["played_at_ms"] = json!(123);
    value["metadata"]["result"] = json!("anything");
    assert!(matches!(parse(&value), Err(KifuError::Json(_))));
}

#[test]
fn article_35_any_royal_allows_check_on_only_one_of_two_royals() {
    let diagram = "12/12/12/5k5+e/12/12/5R5R/12/12/12/12/K11 b - 1 -";
    let mut record = mate(diagram, &["7g7e", "1d1c", "7e7d", "1c1b", "1g1b"]);
    let mut value = valid();
    value["mate_records"] = json!([record]);
    assert!(matches!(parse(&value), Err(KifuError::MateCheck)));
    record["mate_check"] = json!("any_royal");
    value["mate_records"] = json!([record]);
    assert!(parse(&value).is_ok());
}
