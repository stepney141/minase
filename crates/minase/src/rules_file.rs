//! 規則ファイルの読み込み。UTF-8で1行に1要素を書き、`#`から行末まではコメントとする。

use std::error::Error;
use std::fmt;
use std::fs::File;
use std::io::{self, Read};
use std::path::{Path, PathBuf};
use std::str::{self, Utf8Error};

use minase_core::{Rules, rules::RuleSetParseError};

const MAX_BYTES: usize = 65_536;

#[derive(Debug)]
pub struct RulesFileError {
    pub path: PathBuf,
    pub kind: RulesFileErrorKind,
}

#[derive(Debug)]
pub enum RulesFileErrorKind {
    Io(io::Error),
    Utf8(Utf8Error),
    TooLarge,
    Empty,
    Parse(RuleSetParseError),
}

impl RulesFileError {
    fn new(path: &Path, kind: RulesFileErrorKind) -> Self {
        Self {
            path: path.to_owned(),
            kind,
        }
    }
}

impl fmt::Display for RulesFileError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let path = &self.path;
        match &self.kind {
            RulesFileErrorKind::Io(error) => {
                write!(f, "could not read rules file {path:?}: {error}")
            }
            RulesFileErrorKind::Utf8(error) => {
                write!(f, "could not read rules file {path:?}: {error}")
            }
            RulesFileErrorKind::TooLarge => {
                write!(f, "rules file {path:?} exceeds {MAX_BYTES} bytes")
            }
            RulesFileErrorKind::Empty => write!(f, "rules file {path:?} has no rule options"),
            RulesFileErrorKind::Parse(error) => write!(f, "invalid rules file {path:?}: {error}"),
        }
    }
}

impl Error for RulesFileError {
    fn source(&self) -> Option<&(dyn Error + 'static)> {
        match &self.kind {
            RulesFileErrorKind::Io(error) => Some(error),
            RulesFileErrorKind::Utf8(error) => Some(error),
            RulesFileErrorKind::Parse(error) => Some(error),
            RulesFileErrorKind::TooLarge | RulesFileErrorKind::Empty => None,
        }
    }
}

/// LF・CRLFで区切り、コメントと両端の半角空白・タブを除いた非空行を`+`でつなぐ。
/// 行に元から`+`があれば最初の該当行を拒否し、それ以外の要素の検査は規則の解析器に任せる。
pub fn parse(path: &Path, text: &str) -> Result<(String, Rules), RulesFileError> {
    let mut source = String::new();
    for line in text.lines() {
        let element = line
            .split_once('#')
            .map_or(line, |(element, _)| element)
            .trim_matches([' ', '\t']);
        if element.is_empty() {
            continue;
        }
        if element.contains('+') {
            return Err(RulesFileError::new(
                path,
                RulesFileErrorKind::Parse(RuleSetParseError::UnknownOption {
                    input: element.to_owned(),
                }),
            ));
        }
        if !source.is_empty() {
            source.push('+');
        }
        source.push_str(element);
    }
    if source.is_empty() {
        return Err(RulesFileError::new(path, RulesFileErrorKind::Empty));
    }
    let rules = source
        .parse()
        .map_err(|error| RulesFileError::new(path, RulesFileErrorKind::Parse(error)))?;
    Ok((source, rules))
}

/// 上限より1バイト多くまで読み、UTF-8の検査より先に上限超過を判定する。
pub fn read(path: &Path) -> Result<(String, Rules), RulesFileError> {
    let mut bytes = Vec::new();
    File::open(path)
        .and_then(|file| file.take(MAX_BYTES as u64 + 1).read_to_end(&mut bytes))
        .map_err(|error| RulesFileError::new(path, RulesFileErrorKind::Io(error)))?;
    if bytes.len() > MAX_BYTES {
        return Err(RulesFileError::new(path, RulesFileErrorKind::TooLarge));
    }
    let text = str::from_utf8(&bytes)
        .map_err(|error| RulesFileError::new(path, RulesFileErrorKind::Utf8(error)))?;
    parse(path, text)
}

#[cfg(test)]
mod tests;
