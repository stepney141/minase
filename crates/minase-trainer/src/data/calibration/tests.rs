use super::*;
use crate::test_support::{JCSA_RULE_TEXT, TempDir, dataset, two_games, write_teacher};
use minase_core::Position;

fn document() -> Value {
    json!({
        "format":"minase-trainer-teacher-calibration", "trainer_version":"fixture",
        "conditions":{"inputs":[], "validation_split":"hash64(seed, game) % 20 == 0",
            "lookahead":null, "precision":"f64", "search_range":[50.0,4000.0], "iterations":64},
        "classes":[{"generation_commit":"1".repeat(40), "network_checksum":"02".repeat(32),
            "search_budget":200,"rule_set":JCSA_RULE_TEXT,"origin":"random-selfplay","lookahead":null,
            "training_positions":1,"teacher_cp_per_logit":200.0,"at_search_bound":false}]
    })
}

fn fixture(lambda: f64) -> (TempDir, Dataset) {
    let dir = TempDir::new();
    let teacher = dir.join("data.mnsd");
    two_games(&teacher);
    let dataset = dataset(&[teacher], lambda);
    (dir, dataset)
}

fn resolve_document(dir: &TempDir, dataset: &Dataset, input: &Value) -> Result<TeacherCalibration> {
    let path = dir.join("calibration.json");
    fs::write(&path, serde_json::to_vec(input).unwrap()).unwrap();
    TeacherCpPerLogitSource::File(path).resolve(dataset, 400.0)
}

#[test]
fn calibration_rejects_invalid_scale_with_entry_number() {
    let (dir, single_class) = fixture(0.75);
    let assert_invalid = |dataset: &Dataset, mut input: Value, entry: usize, invalid| {
        input["classes"][entry]["teacher_cp_per_logit"] = invalid;
        let invalid = &input["classes"][entry]["teacher_cp_per_logit"];
        let result = resolve_document(&dir, dataset, &input);
        assert!(
            matches!(result, Err(Error::CalibrationScale { entry: reported }) if reported == entry),
            "expected invalid scale at {entry} for {invalid}, got {:?}",
            result.err()
        );
    };
    for invalid in [json!(0.0), json!(-1.0), Value::Null, json!("Infinity")] {
        assert_invalid(&single_class, document(), 0, invalid);
    }

    let second = dir.join("second.mnsd");
    write_teacher(&second, "LISHOGI", 19, &[(0, &Position::initial())]);
    let both_classes = dataset(&[dir.join("data.mnsd"), second], 0.75);
    let mut input = document();
    let mut class = input["classes"][0].clone();
    class["rule_set"] = json!("LISHOGI");
    input["classes"].as_array_mut().unwrap().push(class);
    assert_invalid(&both_classes, input, 1, json!(0.0));
}

#[test]
fn calibration_distinguishes_duplicate_missing_and_unexpected_classes() {
    let (dir, dataset) = fixture(0.75);
    let mut input = document();
    let class = input["classes"][0].clone();
    input["classes"] = json!([class, class]);
    let result = resolve_document(&dir, &dataset, &input);
    let Err(Error::DuplicateCalibrationClass { entry }) = result else {
        panic!("expected duplicate class, got {:?}", result.err());
    };
    assert_eq!(entry, 1);

    input["classes"][1]["search_budget"] = json!(201);
    let result = resolve_document(&dir, &dataset, &input);
    let Err(Error::UnexpectedCalibrationClass { entry }) = result else {
        panic!("expected unexpected class, got {:?}", result.err());
    };
    assert_eq!(entry, 1);

    input["classes"] = json!([]);
    let result = resolve_document(&dir, &dataset, &input);
    let Err(Error::MissingCalibrationClass { class }) = result else {
        panic!("expected missing class, got {:?}", result.err());
    };
    assert_eq!(class, 0);

    input["format"] = json!("unknown");
    let result = resolve_document(&dir, &dataset, &input);
    assert!(
        matches!(result, Err(Error::CalibrationFormat)),
        "expected unknown format, got {:?}",
        result.err()
    );
}

#[test]
fn calibration_matches_all_six_teacher_class_attributes() {
    let (dir, dataset) = fixture(0.75);
    let valid = document();
    let estimates = resolve_document(&dir, &dataset, &valid).unwrap();
    assert_eq!(estimates.teacher_cp_per_logit, [Some(200.0)]);
    for (field, replacement) in [
        ("generation_commit", json!("a".repeat(40))),
        ("network_checksum", json!("ff".repeat(32))),
        ("search_budget", json!(201)),
        (
            "rule_set",
            json!(
                "lion-counter:protected+promotion:standard+repetition:fourfold-draw+exhaustion:standard+royal-capture-only"
            ),
        ),
        ("origin", json!("human-opening-selfplay")),
        ("lookahead", json!({"gamma": 0.9, "plies": 40})),
    ] {
        let mut input = valid.clone();
        input["classes"][0][field] = replacement;
        let result = resolve_document(&dir, &dataset, &input);
        let Err(Error::UnexpectedCalibrationClass { entry }) = result else {
            panic!("{field}: expected unexpected class, got {:?}", result.err());
        };
        assert_eq!(entry, 0, "{field}");
    }
}

#[test]
fn calibration_preserves_raw_json_decode_error() {
    let (dir, dataset) = fixture(0.75);
    let path = dir.join("calibration.json");
    let source = TeacherCpPerLogitSource::File(path.clone());
    let mut input = document();
    input["classes"][0]["teacher_cp_per_logit"] = json!("MARKER");
    let input = input.to_string();
    for invalid in ["NaN", "Infinity", "1e999"] {
        fs::write(&path, input.replace("\"MARKER\"", invalid)).unwrap();
        assert!(
            matches!(
                source.resolve(&dataset, 400.0),
                Err(Error::CalibrationJson(_))
            ),
            "{invalid}"
        );
    }
}

#[test]
fn reordered_inputs_match_by_attributes_and_allow_zero_lambda_without_entries() {
    let dir = TempDir::new();
    let first = dir.join("first.mnsd");
    let second = dir.join("second.mnsd");
    two_games(&first);
    write_teacher(&second, "LISHOGI", 19, &[(0, &Position::initial())]);
    let mut input = document();
    let mut entry = input["classes"][0].clone();
    entry["rule_set"] = json!(
        "lion-counter:unconditional-non-lion+kirin-promotion-recapture+promotion:standard+lance-last-rank-rescue+repetition:fourfold-draw+exhaustion:immediate-bare-king+royal-capture-only"
    );
    entry["teacher_cp_per_logit"] = json!(300.0);
    entry["at_search_bound"] = json!(true);
    input["classes"].as_array_mut().unwrap().push(entry);
    let path = dir.join("calibration.json");
    fs::write(&path, input.to_string()).unwrap();
    let source = TeacherCpPerLogitSource::File(path.clone());
    let active = dataset(&[second, first.clone()], 0.75);
    let resolved = source.resolve(&active, 600.0).unwrap();
    assert_eq!(resolved.teacher_cp_per_logit, [Some(300.0), Some(200.0)]);
    assert_eq!(resolved.teacher_score_multiplier, [Some(2.0), Some(3.0)]);
    assert_eq!(resolved.at_search_bound, [Some(true), Some(false)]);
    let inactive = dataset(&[first], 0.0);
    input["classes"] = json!([]);
    fs::write(&path, input.to_string()).unwrap();
    let resolved = source.resolve(&inactive, 600.0).unwrap();
    assert_eq!(resolved.teacher_cp_per_logit, [None]);
    assert_eq!(resolved.teacher_score_multiplier, [None]);
    assert_eq!(resolved.at_search_bound, [None]);
}
