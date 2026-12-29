use super::*;
use crate::nnue::train::store::DatasetInfo;
use crate::{
    nn::checkpoint::{Configuration, MismatchField},
    test_support::{JCSA_RULE_TEXT, TempDir, nnue_args, two_games, write_teacher},
};

fn config(args: &Args, paths: Vec<&Path>) -> Configuration {
    let info = DatasetInfo {
        paths,
        classes: &[],
        lambdas: &[],
        training: 1,
        validation: 1,
        training_hash: "train-hash".into(),
        validation_hash: "validation-hash".into(),
        subsample: None,
    };
    let architecture = json!({"kind":"Simple", "H":2});
    Configuration::from_document(
        &configuration(args, args.threads.unwrap(), info, architecture, 1).unwrap(),
    )
    .unwrap()
}

#[test]
fn nnue_resume_settings_include_bucket_count_and_exclude_budget() {
    let mut args = nnue_args();
    let saved = config(&args, vec![]);
    assert_eq!(saved.preprocessing["updates_per_epoch"], 1);
    let mut without_epoch_size = saved.clone();
    without_epoch_size
        .preprocessing
        .as_object_mut()
        .unwrap()
        .remove("updates_per_epoch");
    assert!(matches!(
        without_epoch_size.check(&saved),
        Err(crate::nn::Error::CheckpointMismatch(
            MismatchField::Preprocessing
        ))
    ));
    args.superbatches = 3.try_into().unwrap();
    args.time_limit_hours = 12.0;
    args.threads = Some(3);
    args.validation_sample = 2;
    args.validation_superbatches = 3.try_into().unwrap();
    saved.check(&config(&args, vec![])).unwrap();
    args.buckets = 2;
    assert!(matches!(
        saved.check(&config(&args, vec![])),
        Err(crate::nn::Error::CheckpointMismatch(
            MismatchField::Settings
        ))
    ));
    for (change, field) in [
        (
            (|a: &mut Args| a.teacher_cp_per_logit = 679.03) as fn(&mut Args),
            MismatchField::Settings,
        ),
        (|a| a.training.lambda = 0.5, MismatchField::Lambda),
        (|a| a.seed += 1, MismatchField::Seed),
        (|a| a.batch += 1, MismatchField::Batch),
    ] {
        let mut args = nnue_args();
        change(&mut args);
        assert!(
            matches!(saved.check(&config(&args, vec![])), Err(crate::nn::Error::CheckpointMismatch(actual)) if actual == field)
        );
    }

    let mut args = nnue_args();
    args.superbatches = 6.try_into().unwrap();
    args.validation_patience = Some(2.try_into().unwrap());
    args.validation_superbatches = 2.try_into().unwrap();
    args.validate().unwrap();
    let saved_patience = config(&args, vec![]);
    args.validation_superbatches = 3.try_into().unwrap();
    args.validate().unwrap();
    let difference = saved_patience.check(&config(&args, vec![]));
    assert!(
        matches!(
            difference,
            Err(crate::nn::Error::CheckpointMismatch(
                MismatchField::Settings
            ))
        ),
        "{difference:?}"
    );

    let dir = TempDir::new();
    let teacher = dir.join("teacher.mnsd");
    let copy = dir.join("teacher-copy.mnsd");
    two_games(&teacher);
    std::fs::copy(&teacher, &copy).unwrap();
    let args = nnue_args();
    let saved_teacher = config(&args, vec![&teacher]);
    assert!(matches!(
        saved_teacher.check(&config(&args, vec![&copy])),
        Err(crate::nn::Error::CheckpointMismatch(MismatchField::Inputs))
    ));
    let position = minase_core::Position::initial();
    write_teacher(
        &teacher,
        JCSA_RULE_TEXT,
        12,
        &[(0, &position), (4, &position)],
    );
    let difference = saved_teacher.check(&config(&args, vec![&teacher]));
    assert!(
        matches!(
            difference,
            Err(crate::nn::Error::CheckpointMismatch(MismatchField::Inputs))
        ),
        "{difference:?}"
    );
}

#[test]
fn resume_configuration_normalizes_presets_and_explicit_options() {
    // Article 33(6): the named Lishogi set denotes this exact option list.
    let mut args = nnue_args();
    args.rules = "lishogi".into();
    let named = config(&args, vec![]);
    args.rules = "lion-counter:unconditional-non-lion+kirin-promotion-recapture+promotion:standard+lance-last-rank-rescue+repetition:fourfold-draw+exhaustion:immediate-bare-king+royal-capture-only".into();
    let explicit = config(&args, vec![]);
    assert_eq!(named.settings["rules"], args.rules);
    named.check(&explicit).unwrap();
    let jcsa = config(&nnue_args(), vec![]);
    assert!(matches!(
        named.check(&jcsa),
        Err(crate::nn::Error::CheckpointMismatch(
            MismatchField::Settings
        ))
    ));
}

#[test]
fn validation_history_excludes_initial_and_keeps_first_tie() {
    let mut history = ValidationHistory::default();
    history.record(0, 0.25);
    assert_eq!(history.last, Some((0, 0.25)));
    assert_eq!(history.best, None);
    history.record(1, 0.5);
    history.record(2, 0.5);
    history.record(3, 0.5);
    assert_eq!(history.last, Some((3, 0.5)));
    assert_eq!(history.best, Some((1, 0.5)));
    assert_eq!(history.unimproved, 2);
    history.record(4, 0.375);
    assert_eq!(history.best, Some((4, 0.375)));
    assert_eq!(history.unimproved, 0);
}

fn write_validation_rows(path: &Path, losses: [Option<f64>; 4]) {
    let mut rows = String::new();
    for (k, loss) in losses.into_iter().enumerate() {
        rows.push_str(
            &json!({
                "device":"cpu", "superbatch":k, "epochs":k, "validation_loss":loss,
                "statistics":{}, "elapsed_seconds":k, "steps":usize::from(k != 0), "total_steps":k
            })
            .to_string(),
        );
        rows.push('\n');
    }
    std::fs::write(path, rows).unwrap();
}

#[test]
fn resume_rejects_missing_scheduled_validation_loss() {
    let dir = TempDir::new();
    let path = dir.join("training.jsonl");
    write_validation_rows(&path, [Some(0.25), None, None, None]);
    let result = reconcile_log(&path, 3, NonZeroU64::new(2));
    assert!(
        result.is_err(),
        "superbatch 2 must have validation loss at interval 2"
    );
}

#[test]
fn resume_accepts_missing_validation_loss_between_scheduled_rows() {
    let dir = TempDir::new();
    let path = dir.join("training.jsonl");
    write_validation_rows(&path, [Some(0.25), None, Some(0.5), None]);
    let history = reconcile_log(&path, 3, NonZeroU64::new(2)).unwrap();
    assert_eq!(history.last, Some((2, 0.5)));
    assert_eq!(history.best, Some((2, 0.5)));
}

#[test]
fn resume_without_interval_accepts_missing_validation_loss() {
    let dir = TempDir::new();
    let path = dir.join("training.jsonl");
    write_validation_rows(&path, [Some(0.25), Some(0.5), None, Some(0.375)]);
    let history = reconcile_log(&path, 3, None).unwrap();
    assert_eq!(history.last, Some((3, 0.375)));
    assert_eq!(history.best, Some((3, 0.375)));
}

#[test]
fn resume_reconciles_validation_history_at_committed_checkpoint() {
    let dir = TempDir::new();
    let path = dir.join("training.jsonl");
    let rows = [Some(0.25), Some(0.5), None, Some(0.5), Some(0.125)];
    let mut expected = String::new();
    for (k, loss) in rows.into_iter().enumerate() {
        let row = json!({
            "device":"cpu", "superbatch":k, "epochs":k, "validation_loss":loss,
            "statistics":{}, "elapsed_seconds":k, "steps":usize::from(k != 0), "total_steps":k
        });
        expected.push_str(&row.to_string());
        expected.push('\n');
    }
    let committed = expected
        .rfind('\n')
        .and_then(|end| expected[..end].rfind('\n'))
        .unwrap()
        + 1;
    expected.push_str("{\"superbatch\":5");
    std::fs::write(&path, &expected).unwrap();
    let history = reconcile_log(&path, 3, None).unwrap();
    assert_eq!(history.last, Some((3, 0.5)));
    assert_eq!(history.best, Some((1, 0.5)));
    assert_eq!(history.unimproved, 1);
    assert_eq!(
        std::fs::read_to_string(&path).unwrap(),
        expected[..committed]
    );
}
