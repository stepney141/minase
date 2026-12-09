use super::*;
use crate::pst::RemovalReferenceKind;
use crate::{
    data::TeacherCpPerLogitSource,
    nn::{
        self,
        checkpoint::{Configuration as ResumeConfig, MismatchField},
    },
    test_support::{TempDir, dataset, two_games},
};

fn args(dir: &TempDir) -> Args {
    let teacher = dir.join("data.mnsd");
    two_games(&teacher);
    let init = dir.join("pst.bin");
    let mut header = [0_u8; 80];
    header[..4].copy_from_slice(b"MNPT");
    std::fs::write(&init, header).unwrap(); // Configuration only reads the header's identity.
    Args {
        data: vec![teacher],
        teacher_cp_per_logit: TeacherCpPerLogitSource::Calibrate,
        init,
        output_dir: dir.join("run"),
        lr: 0.03,
        epochs: 1,
        patience: 3,
        batch: 1,
        seed: 1,
        removal_penalty: 2.0,
        removal_reference: RemovalReferenceKind::Init,
        lambda: 0.0,
        lookahead_gamma: Some(0.9),
        lookahead_plies: Some(40),
        validation_sample: 1,
        threads: Some(1),
        resume: None,
    }
}

#[test]
fn pst_resume_configuration_keeps_all_trajectory_fields() {
    let dir = TempDir::new();
    let args = args(&dir);
    let input = dataset(&args.data, 0.0);
    let calibration = args.teacher_cp_per_logit.resolve(&input, 400.0).unwrap();
    let config = |a: &Args| {
        ResumeConfig::from_document(
            &configuration(a, a.threads.unwrap(), &input, &calibration, 400.0)
                .unwrap()
                .document,
        )
        .unwrap()
    };
    let saved = config(&args);
    type Change = fn(&mut Args);
    let changes: [(Change, MismatchField); 9] = [
        (|a| a.lr *= 2.0, MismatchField::Lr),
        (|a| a.batch += 1, MismatchField::Batch),
        (|a| a.seed += 1, MismatchField::Seed),
        (|a| a.removal_penalty *= 2.0, MismatchField::RemovalPenalty),
        (
            |a| a.removal_reference = RemovalReferenceKind::V0,
            MismatchField::RemovalReference,
        ),
        (|a| a.lambda = 0.5, MismatchField::Lambda),
        (
            |a| a.lookahead_gamma = Some(0.8),
            MismatchField::LookaheadGamma,
        ),
        (
            |a| a.lookahead_plies = Some(20),
            MismatchField::LookaheadPlies,
        ),
        (
            |a| a.validation_sample += 1,
            MismatchField::ValidationSample,
        ),
    ];
    for (change, expected) in changes {
        let mut current = args.clone();
        change(&mut current);
        assert!(
            matches!(saved.check(&config(&current)), Err(nn::Error::CheckpointMismatch(field)) if field == expected),
            "{expected:?}"
        );
    }
    let mut relocated = args.clone();
    relocated.init = dir.join("copied-pst.bin");
    std::fs::copy(&args.init, &relocated.init).unwrap();
    assert!(matches!(
        saved.check(&config(&relocated)),
        Err(nn::Error::CheckpointMismatch(MismatchField::Inputs))
    ));

    let mut current = args;
    current.epochs = 2;
    current.patience = 5;
    current.threads = Some(3);
    saved.check(&config(&current)).unwrap();
}

#[test]
fn resume_rejects_changes_to_calibration_path_or_document() {
    let dir = TempDir::new();
    let mut args = args(&dir);
    let input = dataset(&args.data, 0.0);
    let file = dir.join("calibration.json");
    let other = dir.join("copy.json");
    let mut doc = json!({
        "format":"minase-trainer-teacher-calibration", "trainer_version":"fixture-v1",
        "conditions":{"inputs":[], "validation_split":"hash64(seed, game) % 20 == 0",
            "lookahead":null, "precision":"f64", "search_range":[50,4000], "iterations":64},
        "classes":[]
    });
    std::fs::write(&file, doc.to_string()).unwrap();
    std::fs::copy(&file, &other).unwrap();
    let config = |a: &Args| {
        let calibration = a.teacher_cp_per_logit.resolve(&input, 400.0).unwrap();
        ResumeConfig::from_document(
            &configuration(a, 1, &input, &calibration, 400.0)
                .unwrap()
                .document,
        )
        .unwrap()
    };
    args.teacher_cp_per_logit = TeacherCpPerLogitSource::File(file.clone());
    let saved = config(&args);
    args.teacher_cp_per_logit =
        TeacherCpPerLogitSource::File(dir.join(".").join("calibration.json"));
    saved.check(&config(&args)).unwrap();
    args.teacher_cp_per_logit = TeacherCpPerLogitSource::File(other);
    assert!(matches!(
        saved.check(&config(&args)),
        Err(nn::Error::CheckpointMismatch(MismatchField::Preprocessing))
    ));
    doc["trainer_version"] = json!("fixture-v2");
    std::fs::write(&file, doc.to_string()).unwrap();
    args.teacher_cp_per_logit = TeacherCpPerLogitSource::File(file);
    assert!(matches!(
        saved.check(&config(&args)),
        Err(nn::Error::CheckpointMismatch(MismatchField::Preprocessing))
    ));
}
