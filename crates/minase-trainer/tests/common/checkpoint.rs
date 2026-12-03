use minase_trainer::nn::checkpoint::MismatchField;
use minase_trainer::nn::npz::{self, Array};
use serde_json::{Value, json};
use std::collections::BTreeMap;

fn encode(arrays: BTreeMap<String, Array>) -> Vec<u8> {
    let entries: Vec<_> = arrays.into_iter().collect();
    npz::encode(
        &entries
            .iter()
            .map(|(k, v)| (k.as_str(), v.clone()))
            .collect::<Vec<_>>(),
    )
    .unwrap()
}

fn change_meta(arrays: &mut BTreeMap<String, Array>, change: impl FnOnce(&mut Value)) {
    let array = arrays.get_mut("meta").unwrap();
    let mut meta = serde_json::from_slice(&array.data).unwrap();
    change(&mut meta);
    array.data = serde_json::to_vec(&meta).unwrap();
    array.shape = vec![array.data.len()];
}

/// 指示書の契約に従い、正当なZIP内の種別・配列集合・dtype・論理形状の違いを拒否する。
pub fn rejects_invalid_schema(bytes: &[u8], accepts: impl Fn(&[u8]) -> bool) {
    let arrays = npz::decode(bytes).unwrap();
    let name = arrays
        .iter()
        .find(|(_, a)| a.dtype == "<f4" && a.shape.len() == 2)
        .unwrap()
        .0
        .clone();
    for case in [
        "kind",
        "missing",
        "extra",
        "dtype",
        "shape",
        "meta_dtype",
        "meta_shape",
    ] {
        let mut changed = arrays.clone();
        match case {
            "kind" => change_meta(&mut changed, |meta| {
                meta["kind"] = if meta["kind"] == "nnue" {
                    json!("pst")
                } else {
                    json!("nnue")
                }
            }),
            "missing" => {
                changed.remove(&name);
            }
            "extra" => {
                changed.insert("extra".into(), changed[&name].clone());
            }
            "dtype" => changed.get_mut(&name).unwrap().dtype = "<i4".into(),
            // 要素数を保ち、ZIP/NPYとして妥当なまま論理形状だけを変える。
            "shape" => changed.get_mut(&name).unwrap().shape.reverse(),
            "meta_dtype" => changed.get_mut("meta").unwrap().dtype = "|i1".into(),
            "meta_shape" => {
                let a = changed.get_mut("meta").unwrap();
                a.shape = vec![1, a.data.len()];
            }
            _ => unreachable!(),
        }
        assert!(!accepts(&encode(changed)), "accepted {case}");
    }
}

pub fn assert_mismatch(mut error: &(dyn std::error::Error + 'static), expected: MismatchField) {
    loop {
        if let Some(minase_trainer::nn::Error::CheckpointMismatch(field)) = error.downcast_ref() {
            assert_eq!(*field, expected);
            return;
        }
        error = error
            .source()
            .expect("expected a typed checkpoint mismatch");
    }
}
