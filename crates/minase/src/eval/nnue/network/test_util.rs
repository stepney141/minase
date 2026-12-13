//! 学習結果に依存しない固定ネット。シードと生成順序も固定して再現可能にする。

use super::*;
use crate::eval::{
    features::{BOARD_FEATURE_COUNT, FEATURE_COUNT, PIECE_STATE_COUNT, mirror_feature},
    piece_values::piece_value_of_state,
};
use minase_core::rng::XorShift64;
use std::num::NonZeroU64;
use std::{fs::File, io, io::Write, path::Path};

/// A型、幅32、除数128の固定ネットを作る。
/// PSQTは駒割だけ、第1層の重みは−8〜8、バイアスは0〜64で、鏡映対を共有する。
/// L1の0〜14行は−16〜16、出力へ直接足す15行は−8〜8、L2は−48〜48、
/// 出力の重みは−64〜64とし、後段のバイアスは0にする。
/// 除数128での切り捨て後にも静かな着手の差を残し、駒割が支配する範囲として選んだ。
/// benchと固定ランダム対局の47標本で後段は最大24 cp、25通りとなり、
/// 初期局面の合法手後は12通りとなる。これらの性質はnetworkの試験で検査する。
pub fn fixed_layer_stack() -> LayerStackNetwork {
    LayerStackNetwork::new(layer_stack_parameters())
        .expect("fixed LayerStack satisfies all constraints")
}

/// Write the fixed LayerStack network to a new fixture file.
///
/// # Errors
///
/// Returns an I/O error if the file cannot be created or written, including
/// [`io::ErrorKind::AlreadyExists`] if the path already exists.
pub fn write_layer_stack_fixture(path: &Path) -> io::Result<()> {
    File::create_new(path)?.write_all(&fixed_layer_stack().encode())
}

/// 固定LayerStackの検証用パラメータを返す。
pub fn layer_stack_parameters() -> LayerStackParameters {
    let width = 32;
    let mut rng = XorShift64::new(NonZeroU64::new(0x7461_7461_7261_5031).unwrap());
    let mut ft_biases = vec![0; width];
    for j in 0..width / 2 {
        ft_biases[j] = (rng.next() % 65) as i16;
        ft_biases[j + width / 2] = ft_biases[j];
    }
    let mut ft_weights = vec![0; FEATURE_COUNT * width];
    for row in 0..FEATURE_COUNT {
        let mirror = mirror_feature(row);
        if row < mirror {
            for j in 0..width {
                let w = (rng.next() % 17) as i16 - 8;
                ft_weights[row * width + j] = w;
                ft_weights[mirror * width + (j + width / 2) % width] = w;
            }
        }
    }
    let mut psqt_weights = vec![0; FEATURE_COUNT];
    for (row, weight) in psqt_weights
        .iter_mut()
        .enumerate()
        .take(BOARD_FEATURE_COUNT)
    {
        let state = row / 144 % PIECE_STATE_COUNT;
        let sign = if row / (144 * PIECE_STATE_COUNT) == 0 {
            1
        } else {
            -1
        };
        *weight = 128 * piece_value_of_state(state) * sign;
    }
    let l1_weights: Vec<_> = (0..16 * width)
        .map(|i| {
            let range = if i / width == 15 { 8 } else { 16 };
            (rng.next() % (2 * range + 1)) as i8 - range as i8
        })
        .collect();
    LayerStackParameters {
        width,
        fv_scale: 128,
        ft_biases,
        ft_weights,
        psqt_bias: 0,
        psqt_weights,
        l1_biases: vec![0; 16],
        l1_weights,
        l2_biases: vec![0; 32],
        l2_weights: (0..32 * 30).map(|_| (rng.next() % 97) as i8 - 48).collect(),
        output_bias: 0,
        output_weights: (0..32)
            .map(|_| ((rng.next() % 129) as i16 - 64) as i8)
            .collect(),
    }
}

/// HalfKP_vm、幅16、除数128の固定ネットを作る。
/// 第1層の重みは−8〜8、バイアスは0〜64、後段の重みは各層とも−32〜32、バイアスは0。
/// 除数128での切り捨て後にも差を残すためにこの範囲を選んだ。
/// benchの最大絶対値は28 cp、初期局面の合法手後は11通りとなる。
/// 第1層の重みだけで30,855,168バイトを保持する。
pub fn fixed_simple() -> SimpleNetwork {
    SimpleNetwork::new(simple_parameters()).expect("fixed Simple satisfies all constraints")
}

pub(super) fn simple_parameters() -> SimpleParameters {
    let width = 16;
    let mut rng = XorShift64::new(NonZeroU64::new(0x7461_7461_7261_5331).unwrap());
    SimpleParameters {
        width,
        fv_scale: 128,
        ft_biases: (0..width).map(|_| (rng.next() % 65) as i16).collect(),
        ft_weights: (0..FeatureSet::HalfKpVm.spec().dimensions() * width)
            .map(|_| (rng.next() % 17) as i16 - 8)
            .collect(),
        l1_biases: vec![0; 32],
        l1_weights: (0..32 * 2 * width)
            .map(|_| (rng.next() % 65) as i8 - 32)
            .collect(),
        l2_biases: vec![0; 32],
        l2_weights: (0..32 * 32).map(|_| (rng.next() % 65) as i8 - 32).collect(),
        output_bias: 0,
        output_weights: (0..32).map(|_| (rng.next() % 65) as i8 - 32).collect(),
    }
}

/// 直接出力の検査用の幅2の合成データ。手番と相手の出力重みを区別する。
pub(super) struct DirectFixture {
    pub(super) scale: i32,
    pub(super) biases: [i16; 2],
    pub(super) features: Vec<i16>,
    pub(super) linear: Vec<[i16; 2]>,
    pub(super) output: [i16; 4],
    pub(super) bias: i32,
}

impl DirectFixture {
    pub(super) fn empty() -> Self {
        Self {
            scale: 65_536,
            biases: [0; 2],
            features: vec![0; 2 * FEATURE_COUNT],
            linear: vec![[0; 2]; FEATURE_COUNT],
            output: [1, 1, -2, -2],
            bias: 0,
        }
    }

    // ヘッダと配列順を仕様から組み立て、各区画のLEB128符号化は製品と共有する。
    pub(super) fn bytes(&self) -> Vec<u8> {
        let mut bytes = b"DSA1".to_vec();
        bytes.extend(2_u32.to_le_bytes());
        bytes.extend(self.scale.to_le_bytes());
        bytes.extend((0xc40b_f6cc_u32 ^ 4).to_le_bytes()); // FNV-1a("A") XOR 2H
        leb128::encode(&mut bytes, &self.biases);
        leb128::encode(&mut bytes, &self.features);
        leb128::encode(&mut bytes, self.linear.as_flattened());
        leb128::encode(&mut bytes, &self.output);
        bytes.extend(self.bias.to_le_bytes());
        bytes
    }
}

/// Builds a width-two direct SCReLU fixture with nonconstant weights for both phases.
pub fn fixed_direct() -> DirectNetwork {
    let mut data = DirectFixture::empty();
    data.biases = [32; 2];
    for row in 0..FEATURE_COUNT {
        let opposite = mirror_feature(row);
        let n = row.min(opposite);
        data.linear[row] = [(n % 71) as i16 - 35, (n % 101) as i16 - 50];
        data.features[2 * row] = (row % 7) as i16 - 3;
        data.features[2 * row + 1] = (opposite % 7) as i16 - 3;
    }
    let Network::Direct(net) = Network::decode(&data.bytes()).expect("valid DSA1 fixture") else {
        unreachable!("DSA1 identifies a direct network")
    };
    net
}
