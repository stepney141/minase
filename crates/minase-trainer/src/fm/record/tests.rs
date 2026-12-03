use super::*;
use crate::{
    data::TeacherCpPerLogitSource,
    nn::{
        self,
        checkpoint::{Configuration as ResumeConfig, MismatchField},
    },
    test_support::{TempDir, dataset, two_games},
};

#[test]
fn fm_resume_configuration_keeps_all_trajectory_fields() {
    let dir = TempDir::new();
    let data = dir.join("data.mnsd");
    two_games(&data);
    let init = dir.join("pst.bin");
    let mut header = [0_u8; 80];
    header[..4].copy_from_slice(b"MNPT");
    std::fs::write(&init, header).unwrap();
    let args = Args {
        data: vec![data],
        teacher_cp_per_logit: TeacherCpPerLogitSource::Calibrate,
        init,
        output_dir: dir.join("run"),
        lr: 0.01,
        epochs: 1,
        patience: 3,
        batch: 1,
        seed: 1,
        weight_decay: 0.01,
        lambda_res: 0.1,
        lambda: 0.0,
        lookahead_gamma: Some(0.9),
        lookahead_plies: Some(40),
        validation_sample: 1,
        threads: Some(1),
        resume: None,
    };
    let input = dataset(&args.data, 0.0);
    let calibration = args.teacher_cp_per_logit.resolve(&input, 400.0).unwrap();
    let config_with_scale = |a: &Args, scale| {
        ResumeConfig::from_document(
            &configuration(a, a.threads.unwrap(), &input, &calibration, scale, &[1, 0])
                .unwrap()
                .document,
        )
        .unwrap()
    };
    let config = |a: &Args| config_with_scale(a, 400.0);
    let saved = config(&args);
    type Change = fn(&mut Args);
    let changes: [(Change, MismatchField); 9] = [
        (|a| a.lr *= 2.0, MismatchField::Lr),
        (|a| a.weight_decay *= 2.0, MismatchField::WeightDecay),
        (|a| a.lambda_res *= 2.0, MismatchField::LambdaRes),
        (|a| a.batch += 1, MismatchField::Batch),
        (|a| a.seed += 1, MismatchField::Seed),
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
    // The reference scale can change without changing the input's recorded identity.
    assert!(matches!(
        saved.check(&config_with_scale(&args, 401.0)),
        Err(nn::Error::CheckpointMismatch(MismatchField::Preprocessing))
    ));

    let mut current = args;
    current.epochs = 2;
    current.patience = 5;
    current.threads = Some(3);
    saved.check(&config(&current)).unwrap();
}
