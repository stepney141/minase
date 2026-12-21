//! The manifest only commits a byte prefix of the append-only attempt journal.
//! Keep its running digest so a commit does not reread the previous attempts.

use std::fs::{File, OpenOptions};
use std::io::{self, BufWriter, Read, Write};
use std::os::unix::fs::OpenOptionsExt;
use std::path::Path;

use serde::Serialize;
use sha2::{Digest, Sha256};

use crate::certificate::JournalPrefix;

const NAME: &str = "attempts.jsonl";

pub(crate) struct Journal {
    writer: BufWriter<File>,
    length: u64,
    digest: Sha256,
}

impl Journal {
    pub(crate) fn create(dir: &Path) -> io::Result<()> {
        File::create_new(dir.join(NAME))?.sync_all()
    }

    pub(crate) fn resume(dir: &Path, committed: &JournalPrefix) -> io::Result<Self> {
        let path = dir.join(NAME);
        let mut file = OpenOptions::new().read(true).append(true).custom_flags(libc::O_NOFOLLOW)
            .open(&path).map_err(|error| io::Error::new(error.kind(), format!("opening {}: {error}", path.display())))?;
        let length = file.metadata()?.len();
        let short = || io::Error::new(io::ErrorKind::UnexpectedEof,
            format!("{NAME} is shorter than its committed prefix of {} bytes", committed.bytes));
        if length < committed.bytes { return Err(short()); }
        let mut digest = Sha256::new();
        let mut input = (&mut file).take(committed.bytes);
        let mut buffer = [0; 64 * 1024];
        while input.limit() != 0 {
            let read = input.read(&mut buffer)?;
            if read == 0 { return Err(short()); }
            digest.update(&buffer[..read]);
        }
        if format!("{:x}", digest.clone().finalize()) != committed.sha256 {
            return Err(io::Error::new(io::ErrorKind::InvalidData, format!("{NAME} committed prefix SHA-256 mismatch")));
        }
        if length > committed.bytes {
            file.set_len(committed.bytes)?;
            file.sync_all()?;
        }
        Ok(Self { writer: BufWriter::new(file), length: committed.bytes, digest })
    }

    pub(crate) fn append(&mut self, row: &impl Serialize) -> Result<JournalPrefix, Box<dyn std::error::Error>> {
        serde_json::to_writer(&mut *self, row)?;
        self.write_all(b"\n")?;
        self.flush()?;
        self.writer.get_ref().sync_all()?;
        Ok(JournalPrefix { bytes: self.length, sha256: format!("{:x}", self.digest.clone().finalize()) })
    }
}

impl Write for Journal {
    fn write(&mut self, bytes: &[u8]) -> io::Result<usize> {
        self.length.checked_add(bytes.len() as u64)
            .ok_or_else(|| io::Error::other("attempt journal length overflow"))?;
        let written = self.writer.write(bytes)?;
        self.digest.update(&bytes[..written]);
        self.length += written as u64;
        Ok(written)
    }

    fn flush(&mut self) -> io::Result<()> { self.writer.flush() }
}
