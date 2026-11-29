//! 外部のNNUEファイルの読み込みと識別。

use super::network::{FormatError, Network};
use sha2::{Digest, Sha256};
use std::{
    fmt, io,
    path::{Path, PathBuf},
    sync::Arc,
};

/// 同じバイト列から復号したネットと、ファイル全体のSHA-256。
pub struct NetworkFile {
    /// 検証済みのネット。
    network: Arc<Network>,
    /// ヘッダを含むファイル全体のSHA-256。
    sha256: [u8; 32],
}

impl NetworkFile {
    /// 同じファイルのバイト列から復号した検証済みのネットを返す。
    pub fn network(&self) -> &Arc<Network> {
        &self.network
    }

    /// ヘッダを含むファイル全体のSHA-256を返す。
    pub fn sha256(&self) -> &[u8; 32] {
        &self.sha256
    }
}

/// 外部のNNUEファイルを読み込めない原因。
#[derive(Debug)]
pub enum NetworkFileError {
    /// ファイルの読み取りに失敗した。
    Read {
        /// 指定されたパス。
        path: PathBuf,
        /// 読み取りの原因。
        source: io::Error,
    },
    /// ファイルの復号に失敗した。
    Decode {
        /// 指定されたパス。
        path: PathBuf,
        /// 復号の原因。
        source: FormatError,
    },
}

impl fmt::Display for NetworkFileError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Read { path, source } => write!(
                f,
                "failed to read NNUE network file '{}': {source}",
                path.display()
            ),
            Self::Decode { path, source } => write!(
                f,
                "invalid NNUE network file '{}': {source}",
                path.display()
            ),
        }
    }
}

impl std::error::Error for NetworkFileError {
    fn source(&self) -> Option<&(dyn std::error::Error + 'static)> {
        match self {
            Self::Read { source, .. } => Some(source),
            Self::Decode { source, .. } => Some(source),
        }
    }
}

/// バイト列からネットを復号し、ヘッダを含む全体のSHA-256を識別子とする。
///
/// # Errors
/// ネットの形式や値が不正なら、復号の原因を返す。
pub fn decode_network_file(bytes: &[u8]) -> Result<NetworkFile, FormatError> {
    let network = Network::decode(bytes)?;
    Ok(NetworkFile {
        network: Arc::new(network),
        sha256: Sha256::digest(bytes).into(),
    })
}

/// ファイルを1回読み、同じバイト列からネットと識別子を得る。
/// 識別子はヘッダを含むファイル全体のSHA-256である。
///
/// # Errors
/// 読み取りと復号の失敗を区別し、パスと元の原因を保持する。
pub fn read_network_file(path: &Path) -> Result<NetworkFile, NetworkFileError> {
    let bytes = std::fs::read(path).map_err(|source| NetworkFileError::Read {
        path: path.to_owned(),
        source,
    })?;
    decode_network_file(&bytes).map_err(|source| NetworkFileError::Decode {
        path: path.to_owned(),
        source,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::eval::nnue::input::FeatureSet;

    #[test]
    fn decode_network_file_identifies_the_entire_fixture() {
        let bytes = include_bytes!("../../../nets/test-layer-stack.bin");
        let file = decode_network_file(bytes).unwrap();
        assert_eq!(file.network().feature_set(), FeatureSet::A);
        assert_eq!(
            file.sha256(),
            &[
                0x1a, 0xae, 0x95, 0xc6, 0x31, 0xa2, 0x58, 0x00, 0xcd, 0x27, 0x7b, 0x18, 0x5b, 0xe1,
                0xf4, 0xa9, 0x54, 0x7a, 0xea, 0x48, 0x51, 0x11, 0x05, 0xff, 0xd8, 0x86, 0xc5, 0x6a,
                0xe7, 0x49, 0x16, 0xb3,
            ]
        );
    }

    #[test]
    fn decode_network_file_preserves_format_errors() {
        assert!(matches!(
            decode_network_file(&[]),
            Err(FormatError::Truncated { section: "version" })
        ));
        assert!(matches!(
            decode_network_file(&[0; 4]),
            Err(FormatError::Version { actual: 0 })
        ));
    }
}
