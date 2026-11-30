//! 外部のNNUEファイルの読み込みと識別。

use super::network::{FormatError, Network};
use sha2::{Digest, Sha256};
use std::{
    fmt, io,
    path::{Path, PathBuf},
    sync::Arc,
};

/// Validated NNUE [`Network`] decoded from a byte buffer together with its full-file SHA-256
/// digest.
pub struct NetworkFile {
    // 検証済みのネット。
    network: Arc<Network>,
    // ヘッダを含むファイル全体のSHA-256。
    sha256: [u8; 32],
}

impl NetworkFile {
    /// Returns the validated [`Network`] decoded from the file bytes.
    pub fn network(&self) -> &Arc<Network> {
        &self.network
    }

    /// Returns the SHA-256 digest of the entire file, including its header.
    pub fn sha256(&self) -> &[u8; 32] {
        &self.sha256
    }
}

/// Error returned when reading or decoding an external NNUE file via [`read_network_file`].
#[derive(Debug)]
pub enum NetworkFileError {
    /// Reading the file from the filesystem failed.
    Read {
        /// Path passed to [`read_network_file`].
        path: PathBuf,
        /// Underlying I/O error.
        source: io::Error,
    },
    /// Decoding or validating the network payload failed.
    Decode {
        /// Path passed to [`read_network_file`].
        path: PathBuf,
        /// Underlying format or parameter validation error.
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

/// Decodes an NNUE [`Network`] from `bytes` and computes the SHA-256 digest of the entire slice,
/// including its header.
///
/// # Errors
///
/// Returns [`FormatError`] if `bytes` is truncated, has trailing bytes, fails header or hash
/// validation, or violates quantized parameter constraints.
///
/// # Examples
///
/// ```no_run
/// use minase::eval::nnue::decode_network_file;
///
/// let bytes = std::fs::read("network.bin")?;
/// let file = decode_network_file(&bytes)?;
/// println!("width = {}", file.network().width());
/// # Ok::<(), Box<dyn std::error::Error>>(())
/// ```
pub fn decode_network_file(bytes: &[u8]) -> Result<NetworkFile, FormatError> {
    let network = Network::decode(bytes)?;
    Ok(NetworkFile {
        network: Arc::new(network),
        sha256: Sha256::digest(bytes).into(),
    })
}

/// Reads an external NNUE file once from `path`, decodes its [`Network`], and computes the
/// full-file SHA-256 digest from the same bytes.
///
/// # Errors
///
/// Returns [`NetworkFileError::Read`] if reading `path` fails, or [`NetworkFileError::Decode`] if
/// decoding or parameter validation fails.
///
/// # Examples
///
/// ```no_run
/// use std::path::Path;
/// use minase::eval::nnue::read_network_file;
///
/// let file = read_network_file(Path::new("network.bin"))?;
/// println!("sha256 = {:02x?}", file.sha256());
/// # Ok::<(), Box<dyn std::error::Error>>(())
/// ```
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
