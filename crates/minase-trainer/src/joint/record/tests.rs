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
fn joint_resume_configuration_keeps_all_trajectory_fields() {
    let dir = TempDir::new();
    let data = dir.join("data.mnsd");
    two_games(&data);
    let base = dir.join("base.bin");
    let fm_reference = dir.join("ref.bin");
    let pst_init = dir.join("pst.npz");
    let fm_init = dir.join("fm.npz");
    let mut header = [0_u8; 80];
    header[..4].copy_from_slice(b"MNPT");
    for path in [&base, &fm_reference] {
        std::fs::write(path, header).unwrap();
    }
    for path in [&pst_init, &fm_init] {
        std::fs::write(path, b"PK\x03\x04").unwrap();
    }
    let args = Args {
        data: vec![data],
        teacher_cp_per_logit: TeacherCpPerLogitSource::Calibrate,
        base,
        pst_init,
        fm_init,
        fm_reference,
        output_dir: dir.join("run"),
        pst_lr: 0.03,
        fm_lr: 0.01,
        epochs: 1,
        patience: 3,
        batch: 1,
        seed: 1,
        fm_weight_decay: 0.01,
        removal_penalty: 2.0,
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
    let config = |a: &Args| {
        ResumeConfig::from_document(
            &configuration(
                a,
                a.threads.unwrap(),
                &input,
                &calibration,
                400.0,
                (&[1, 0], 0),
            )
            .unwrap()
            .document,
        )
        .unwrap()
    };
    let saved = config(&args);
    type Change = fn(&mut Args);
    let changes: [(Change, MismatchField); 11] = [
        (|a| a.pst_lr *= 2.0, MismatchField::PstLr),
        (|a| a.fm_lr *= 2.0, MismatchField::FmLr),
        (|a| a.fm_weight_decay *= 2.0, MismatchField::FmWeightDecay),
        (|a| a.batch += 1, MismatchField::Batch),
        (|a| a.seed += 1, MismatchField::Seed),
        (|a| a.removal_penalty *= 2.0, MismatchField::RemovalPenalty),
        (|a| a.lambda_res *= 2.0, MismatchField::LambdaRes),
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
    type InputPath = fn(&mut Args) -> &mut std::path::PathBuf;
    let paths: [InputPath; 4] = [
        |a| &mut a.base,
        |a| &mut a.pst_init,
        |a| &mut a.fm_init,
        |a| &mut a.fm_reference,
    ];
    for get_path in paths {
        let mut relocated = args.clone();
        let path = get_path(&mut relocated);
        let copy = path.with_extension("copy");
        std::fs::copy(path.as_path(), &copy).unwrap();
        *path = copy;
        assert!(
            matches!(
                saved.check(&config(&relocated)),
                Err(nn::Error::CheckpointMismatch(MismatchField::Inputs))
            ),
            "{relocated:?}"
        );
    }

    let mut current = args;
    current.epochs = 2;
    current.patience = 5;
    current.threads = Some(3);
    saved.check(&config(&current)).unwrap();
}
