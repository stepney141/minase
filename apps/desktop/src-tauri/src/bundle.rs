//! Bundled engine and evaluation network resolution and verification.
//!
//! Paths are resolved from the absolute GUI executable path. On Windows the
//! sidecar is beside the executable and resources are in its `resources/`
//! subdirectory. On macOS the sidecar is in `Contents/MacOS/` and resources are
//! in `Contents/Resources/resources/`. On Linux the sidecar is in `bin/` and
//! resources are in `lib/Minase/resources/` under the same installation root.
//! The sidecar name is `minase` on AArch64 or `minase-v2`/`minase-v3` on x86-64,
//! with an `.exe` suffix on Windows.
//!
//! `EvalFileName` carries only the filename for the USI `EvalFile` option. The
//! child process sets `Command::current_dir` to `resource_dir` so whitespace in
//! the extraction path never passes through USI option parsing. Preflight checks
//! the sidecar's presence and verifies the network file's SHA-256 against the
//! manifest. The handshake requires the expected `id name` and exactly one
//! matching `network_sha256` report. The default thread count is
//! `clamp(logical_cores / 2, 1, 4)` (one if unavailable), and `USI_Hash` defaults
//! to 256 MiB.

use crate::persistence::EngineThreads;
use std::io;
use std::num::NonZeroUsize;
use std::path::{Path, PathBuf};

use thiserror::Error;

use crate::cpu::X86EngineVariant;

pub const STANDARD_NET_FILENAME: &str = env!("MINASE_NET_FILENAME");
pub const STANDARD_NET_HF_REPO: &str = env!("MINASE_NET_HF_REPO");
pub const STANDARD_NET_HF_REVISION: &str = env!("MINASE_NET_HF_REVISION");
pub const STANDARD_NET_SIZE_BYTES: u64 =
    match u64::from_str_radix(env!("MINASE_NET_SIZE_BYTES"), 10) {
        Ok(bytes) => bytes,
        Err(_) => panic!("build script emitted an invalid standard network size"),
    };
pub const STANDARD_NET_SHA256: &str = env!("MINASE_NET_SHA256");
pub const EXPECTED_ENGINE_VERSION: &str = env!("MINASE_ENGINE_VERSION");
pub const DEFAULT_USI_HASH_MIB: u32 = 256;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum BundlePlatform {
    Windows,
    MacOs,
    Linux,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum BundleArch {
    X86_64(X86EngineVariant),
    Aarch64,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct BundledPaths {
    pub engine_binary: PathBuf,
    pub resource_dir: PathBuf,
    pub eval_file_name: EvalFileName,
}

impl BundledPaths {
    pub fn eval_file_path(&self) -> PathBuf {
        self.resource_dir.join(self.eval_file_name.as_str())
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct EngineManifest {
    pub expected_id_name: String,
    pub expected_net_sha256: String,
}

impl EngineManifest {
    pub fn standard() -> Self {
        Self {
            expected_id_name: format!("minase {EXPECTED_ENGINE_VERSION}"),
            expected_net_sha256: STANDARD_NET_SHA256.to_owned(),
        }
    }
}

#[derive(Debug, Error)]
pub enum BundleError {
    #[error("executable path must be absolute: {0}")]
    RelativeExecutable(PathBuf),
    #[error("invalid bundle directory layout for executable: {0}")]
    InvalidBundleLayout(PathBuf),
    #[error("invalid evaluation network file name: {0}")]
    InvalidEvalFileName(String),
    #[error("bundled engine binary is missing: {0}")]
    MissingEngineBinary(PathBuf),
    #[error("bundled evaluation network is missing: {0}")]
    MissingEvalFile(PathBuf),
    #[error("bundle file I/O failed: {0}")]
    Io(#[from] io::Error),
    #[error("evaluation network SHA-256 mismatch: expected {expected}, got {actual}")]
    EvalFileSha256Mismatch { expected: String, actual: String },
    #[error("engine id name mismatch: expected {expected}, got {actual:?}")]
    EngineIdMismatch {
        expected: String,
        actual: Option<String>,
    },
    #[error("engine reported unexpected network_sha256: expected {expected}, got {actual:?}")]
    NetworkSha256Mismatch {
        expected: String,
        actual: Vec<String>,
    },
}

pub fn resolve_bundled_paths(
    platform: BundlePlatform,
    arch: BundleArch,
    executable: &Path,
    eval_file_name: &str,
) -> Result<BundledPaths, BundleError> {
    if !executable.is_absolute() {
        return Err(BundleError::RelativeExecutable(executable.to_path_buf()));
    }
    let eval_file_name = EvalFileName::try_from(eval_file_name)?;
    let invalid = || BundleError::InvalidBundleLayout(executable.to_path_buf());
    let dir = executable.parent().ok_or_else(invalid)?;
    let name = match arch {
        BundleArch::Aarch64 => "minase",
        BundleArch::X86_64(X86EngineVariant::V2) => "minase-v2",
        BundleArch::X86_64(X86EngineVariant::V3) => "minase-v3",
    };
    let (engine_binary, resource_dir) = match platform {
        BundlePlatform::Windows => (dir.join(format!("{name}.exe")), dir.join("resources")),
        BundlePlatform::MacOs => {
            let contents = dir.parent().ok_or_else(invalid)?;
            if !dir.ends_with("MacOS") || !contents.ends_with("Contents") {
                return Err(invalid());
            }
            (dir.join(name), contents.join("Resources/resources"))
        }
        BundlePlatform::Linux => {
            if !dir.ends_with("bin") {
                return Err(invalid());
            }
            let root = dir.parent().ok_or_else(invalid)?;
            (dir.join(name), root.join("lib/Minase/resources"))
        }
    };
    Ok(BundledPaths {
        engine_binary,
        resource_dir,
        eval_file_name,
    })
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct EvalFileName(String);

impl EvalFileName {
    pub fn standard() -> Self {
        Self::try_from(STANDARD_NET_FILENAME).expect("standard evaluation file name")
    }

    pub fn as_str(&self) -> &str {
        &self.0
    }
}

impl std::fmt::Display for EvalFileName {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(self.as_str())
    }
}

impl TryFrom<String> for EvalFileName {
    type Error = BundleError;

    fn try_from(name: String) -> Result<Self, Self::Error> {
        if name.is_empty()
            || matches!(name.as_str(), "." | "..")
            || name.contains(['/', '\\', ':', '\n', '\r', '\t', '\0'])
            || name.trim() != name
            || name.contains("  ")
        {
            return Err(BundleError::InvalidEvalFileName(name));
        }
        Ok(Self(name))
    }
}

impl TryFrom<&str> for EvalFileName {
    type Error = BundleError;

    fn try_from(name: &str) -> Result<Self, Self::Error> {
        name.parse()
    }
}

impl std::str::FromStr for EvalFileName {
    type Err = BundleError;

    fn from_str(name: &str) -> Result<Self, Self::Err> {
        Self::try_from(name.to_owned())
    }
}

pub fn verify_bundled_startup_files(
    paths: &BundledPaths,
    manifest: &EngineManifest,
) -> Result<(), BundleError> {
    if !paths.engine_binary.is_file() {
        return Err(BundleError::MissingEngineBinary(
            paths.engine_binary.clone(),
        ));
    }
    compute_and_verify_sha256(&paths.eval_file_path(), &manifest.expected_net_sha256)?;
    Ok(())
}

pub fn compute_and_verify_sha256(path: &Path, expected_hex: &str) -> Result<String, BundleError> {
    use sha2::{Digest, Sha256};
    let mut file = std::fs::File::open(path).map_err(|err| {
        if err.kind() == io::ErrorKind::NotFound {
            BundleError::MissingEvalFile(path.to_path_buf())
        } else {
            BundleError::Io(err)
        }
    })?;
    let mut digest = Sha256::new();
    io::copy(&mut file, &mut digest)?;
    let actual = format!("{:x}", digest.finalize());
    if actual != expected_hex {
        return Err(BundleError::EvalFileSha256Mismatch {
            expected: expected_hex.to_owned(),
            actual,
        });
    }
    Ok(actual)
}

pub fn verify_handshake_id(
    manifest: &EngineManifest,
    id_name: Option<&str>,
) -> Result<(), BundleError> {
    if id_name == Some(manifest.expected_id_name.as_str()) {
        return Ok(());
    }
    Err(BundleError::EngineIdMismatch {
        expected: manifest.expected_id_name.clone(),
        actual: id_name.map(str::to_owned),
    })
}

pub fn verify_ready_network_sha256(
    manifest: &EngineManifest,
    reported_hashes: &[&str],
) -> Result<(), BundleError> {
    if reported_hashes == [manifest.expected_net_sha256.as_str()] {
        return Ok(());
    }
    Err(BundleError::NetworkSha256Mismatch {
        expected: manifest.expected_net_sha256.clone(),
        actual: reported_hashes.iter().map(|s| (*s).to_owned()).collect(),
    })
}

pub fn default_threads_for_logical_cores(logical_cores: Option<NonZeroUsize>) -> EngineThreads {
    let threads = logical_cores.map_or(1, |n| (n.get() / 2).clamp(1, 4));
    EngineThreads::new(threads as u32).expect("1..=4 threads")
}
