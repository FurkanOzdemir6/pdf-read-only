//! Where a document's bytes come from: a buffer in memory, or a file read
//! by offset.
//!
//! ISO 32000-1:2008 §7.5.5 has a reader find the cross-reference section
//! from the end of the file and every object by its byte offset (§7.5.4,
//! §7.5.6; Annex F describes the same random access by offset), so nothing
//! in the format asks for the whole file in memory. A document opened from
//! a path reads the bytes it needs, when it needs them, through a small
//! block cache of fixed size; one given bytes reads from them in place.
//!
//! The file is not memory-mapped. A map makes the file's bytes look like
//! memory the process owns, and a file another process truncates turns the
//! next read of a vanished page into `SIGBUS` — a crash, not an error.
//! Positional reads see the same truncation as a short read, which is
//! reported.
//!
//! A file that changes after it was opened is not read as if it had not:
//! its length and modification time are recorded at open, and a read that
//! finds either different, or comes up short, is an error — "the file
//! changed or was truncated since it was opened" — never zero-filled or
//! partial bytes. Once seen, the change sticks: every later read fails too,
//! cached blocks included. The check is as good as those two values: a
//! rewrite that keeps the length and restores the modification time (or
//! lands within the file system's time granularity) is not seen, which is
//! why the file must not be changed while a document has it open. Replacing
//! the file — a new file renamed over the path, as this crate's own saves
//! do — leaves an open document reading the file it opened.

#[cfg(not(target_arch = "wasm32"))]
use crate::cache::MutexExt;
use std::io::{self, BufRead, Read, Seek, SeekFrom};
use std::sync::Arc;
#[cfg(not(target_arch = "wasm32"))]
use std::sync::Mutex;

/// The bytes one cached block holds.
#[cfg(not(target_arch = "wasm32"))]
pub(crate) const BLOCK_SIZE: usize = 64 * 1024;

/// A document's bytes: a shared buffer, or a file read by offset. Either
/// may be a prefix of what it reads from — the revision a signature
/// covers, read without copying it (§12.8.1).
#[derive(Clone)]
pub(crate) enum ByteSource {
    /// Bytes held in memory; the first `len` of them are the document.
    Memory { bytes: Arc<Vec<u8>>, len: usize },
    /// A file; its first `len` bytes are the document.
    #[cfg(not(target_arch = "wasm32"))]
    File { file: Arc<FileSource>, len: u64 },
}

impl ByteSource {
    /// A source over `bytes`, all of them.
    pub(crate) fn memory(bytes: Arc<Vec<u8>>) -> Self {
        let len = bytes.len();
        Self::Memory { bytes, len }
    }

    /// The document's length in bytes.
    pub(crate) fn len(&self) -> u64 {
        match self {
            Self::Memory { len, .. } => *len as u64,
            #[cfg(not(target_arch = "wasm32"))]
            Self::File { len, .. } => *len,
        }
    }

    /// Whether the bytes are read from a file.
    #[cfg(test)]
    pub(crate) fn is_file(&self) -> bool {
        match self {
            Self::Memory { .. } => false,
            #[cfg(not(target_arch = "wasm32"))]
            Self::File { .. } => true,
        }
    }

    /// A reader of the document's bytes, from its first byte.
    pub(crate) fn reader(&self) -> SourceReader {
        match self {
            Self::Memory { bytes, len } => SourceReader::Memory(io::Cursor::new(SharedBytes {
                bytes: Arc::clone(bytes),
                len: *len,
            })),
            #[cfg(not(target_arch = "wasm32"))]
            Self::File { file, len } => SourceReader::File(FileCursor::new(Arc::clone(file), *len)),
        }
    }

    /// Fill `buf` with the bytes at `offset`: all of them, or an error. A
    /// range past the document's end is an `UnexpectedEof` error.
    pub(crate) fn read_exact_at(&self, offset: u64, buf: &mut [u8]) -> io::Result<()> {
        let within = offset
            .checked_add(buf.len() as u64)
            .is_some_and(|end| end <= self.len());
        if !within {
            return Err(io::Error::new(
                io::ErrorKind::UnexpectedEof,
                format!(
                    "bytes {offset}..+{} lie past the document's {} bytes",
                    buf.len(),
                    self.len()
                ),
            ));
        }
        match self {
            Self::Memory { bytes, .. } => {
                // `offset + buf.len()` is within `len`, which is a `usize`.
                let at = offset as usize;
                buf.copy_from_slice(&bytes[at..at + buf.len()]);
                Ok(())
            },
            #[cfg(not(target_arch = "wasm32"))]
            Self::File { file, .. } => file.read_exact_at(offset, buf),
        }
    }

    /// An error once a read has found the file changed (no new check of the
    /// file: see [`Self::check_unchanged`]); never for bytes in memory.
    pub(crate) fn ensure_not_found_changed(&self) -> io::Result<()> {
        match self {
            Self::Memory { .. } => Ok(()),
            #[cfg(not(target_arch = "wasm32"))]
            Self::File { file, .. } => file.ensure_not_found_changed(),
        }
    }

    /// Call `visit` with the document's bytes in order, a window at a time,
    /// for a scan that looks for patterns starting anywhere in them.
    ///
    /// Each call is `visit(base, window, from, to)`: `window` is the bytes
    /// from offset `base`, and the patterns to look for are those starting
    /// at an index in `from..to`. The window holds the byte before `from`
    /// (when there is one), for a pattern that must follow a line break,
    /// and `overlap` bytes after `to` (fewer at the end), so a pattern of
    /// up to `overlap` bytes that starts before `to` is wholly in it. The
    /// `from..to` ranges of successive calls tile the document. Bytes in
    /// memory are one window, not copied. Stops early when `visit` returns
    /// `false`.
    pub(crate) fn scan_windows(
        &self,
        step: usize,
        overlap: usize,
        mut visit: impl FnMut(u64, &[u8], usize, usize) -> bool,
    ) -> io::Result<()> {
        match self {
            Self::Memory { bytes, len } => {
                // One window: in memory there is nothing to bound.
                let _ = (step, overlap);
                visit(0, &bytes[..*len], 0, *len);
                Ok(())
            },
            #[cfg(not(target_arch = "wasm32"))]
            Self::File { .. } => {
                let len = self.len();
                let mut at = 0u64;
                let mut buf = Vec::new();
                while at < len {
                    let base = at.saturating_sub(1);
                    let from = (at - base) as usize;
                    let want = (from + step + overlap) as u64;
                    let n =
                        usize::try_from((len - base).min(want)).unwrap_or(from + step + overlap);
                    buf.resize(n, 0);
                    self.read_exact_at(base, &mut buf)?;
                    let to = (from + step).min(n);
                    if !visit(base, &buf, from, to) {
                        break;
                    }
                    at += step as u64;
                }
                Ok(())
            },
        }
    }

    /// Whether `needle` occurs in the document.
    #[cfg_attr(
        any(not(feature = "signatures"), target_arch = "wasm32"),
        allow(dead_code)
    )]
    pub(crate) fn contains(&self, needle: &[u8]) -> io::Result<bool> {
        if needle.is_empty() {
            return Ok(true);
        }
        let mut found = false;
        self.scan_windows(1 << 20, needle.len() - 1, |_, window, from, to| {
            found = window[from..]
                .windows(needle.len())
                .take(to - from)
                .any(|w| w == needle);
            !found
        })?;
        Ok(found)
    }

}

/// A shared buffer, of which the first `len` bytes are served.
#[derive(Clone)]
pub(crate) struct SharedBytes {
    bytes: Arc<Vec<u8>>,
    len: usize,
}

impl AsRef<[u8]> for SharedBytes {
    fn as_ref(&self) -> &[u8] {
        &self.bytes[..self.len]
    }
}

/// A reader of a [`ByteSource`]: `Read`, `Seek` and `BufRead` over the
/// document's bytes.
///
/// `fill_buf` serves bytes in place without copying them: from the buffer
/// for bytes in memory, from a cached block for a file. It returns some of
/// what follows the position, never necessarily all of it — a block's
/// worth for a file — and an empty slice only at the document's end; a
/// caller that needs more consumes and fills again, as `BufRead` intends.
pub(crate) enum SourceReader {
    Memory(io::Cursor<SharedBytes>),
    #[cfg(not(target_arch = "wasm32"))]
    File(FileCursor),
}

impl Read for SourceReader {
    fn read(&mut self, buf: &mut [u8]) -> io::Result<usize> {
        match self {
            Self::Memory(r) => r.read(buf),
            #[cfg(not(target_arch = "wasm32"))]
            Self::File(r) => r.read(buf),
        }
    }
}

impl Seek for SourceReader {
    fn seek(&mut self, pos: SeekFrom) -> io::Result<u64> {
        match self {
            Self::Memory(r) => r.seek(pos),
            #[cfg(not(target_arch = "wasm32"))]
            Self::File(r) => r.seek(pos),
        }
    }
}

impl BufRead for SourceReader {
    fn fill_buf(&mut self) -> io::Result<&[u8]> {
        match self {
            Self::Memory(r) => r.fill_buf(),
            #[cfg(not(target_arch = "wasm32"))]
            Self::File(r) => r.fill_buf(),
        }
    }

    fn consume(&mut self, amt: usize) {
        match self {
            Self::Memory(r) => r.consume(amt),
            #[cfg(not(target_arch = "wasm32"))]
            Self::File(r) => r.consume(amt),
        }
    }
}

/// The error for a file that is no longer the one opened.
#[cfg(not(target_arch = "wasm32"))]
fn changed_error(path: &std::path::Path, what: &str) -> io::Error {
    io::Error::other(format!(
        "the file changed or was truncated since it was opened ({what}): {}",
        path.display()
    ))
}

/// What identifies the file's state at open: its length and modification
/// time.
#[cfg(not(target_arch = "wasm32"))]
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
struct FileState {
    len: u64,
    modified: Option<std::time::SystemTime>,
}

#[cfg(not(target_arch = "wasm32"))]
impl FileState {
    fn of(meta: &std::fs::Metadata) -> Self {
        Self {
            len: meta.len(),
            modified: meta.modified().ok(),
        }
    }
}

/// An open file read by offset, through a bounded block cache.
///
/// Reads are positional — `pread` on Unix, `ReadFile` at an offset on
/// Windows — so threads share the one handle without a shared position to
/// race on. Elsewhere a mutex holds the seek and the read together.
#[cfg(not(target_arch = "wasm32"))]
pub(crate) struct FileSource {
    #[cfg(any(unix, windows))]
    file: std::fs::File,
    #[cfg(not(any(unix, windows)))]
    file: Mutex<std::fs::File>,
    path: std::path::PathBuf,
    /// The file as it was at open.
    opened: FileState,
    /// The file's length at open: the bytes there are to read.
    len: u64,
    /// Set once a read found the file changed; every read fails after.
    changed: std::sync::atomic::AtomicBool,
    cache: Mutex<BlockCache>,
}

#[cfg(not(target_arch = "wasm32"))]
impl FileSource {

    /// The bytes the cache holds now (for its bound's test).
    #[cfg(test)]
    pub(crate) fn cached_bytes(&self) -> usize {
        self.cache.lock_or_recover().bytes()
    }

    fn metadata(&self) -> io::Result<std::fs::Metadata> {
        #[cfg(any(unix, windows))]
        {
            self.file.metadata()
        }
        #[cfg(not(any(unix, windows)))]
        {
            self.file.lock_or_recover().metadata()
        }
    }

    /// An error when the file's length or modification time is not what it
    /// was at open, or a read has already found it changed.
    pub(crate) fn check_unchanged(&self) -> io::Result<()> {
        use std::sync::atomic::Ordering;
        if self.changed.load(Ordering::Acquire) {
            return Err(changed_error(&self.path, "an earlier read found it changed"));
        }
        let now = FileState::of(&self.metadata()?);
        if now != self.opened {
            self.changed.store(true, Ordering::Release);
            let what = if now.len != self.opened.len {
                format!("{} bytes at open, {} now", self.opened.len, now.len)
            } else {
                "modified since".to_string()
            };
            return Err(changed_error(&self.path, &what));
        }
        Ok(())
    }

    /// One positional read; the platform's own.
    fn pread(&self, offset: u64, buf: &mut [u8]) -> io::Result<usize> {
        #[cfg(unix)]
        {
            std::os::unix::fs::FileExt::read_at(&self.file, buf, offset)
        }
        #[cfg(windows)]
        {
            std::os::windows::fs::FileExt::seek_read(&self.file, buf, offset)
        }
        #[cfg(not(any(unix, windows)))]
        {
            use std::io::{Read as _, Seek as _};
            let mut file = self.file.lock_or_recover();
            file.seek(SeekFrom::Start(offset))?;
            file.read(buf)
        }
    }

    /// Fill `buf` from `offset`, which with `buf` lies within the length at
    /// open; a short read, or the file found changed after the read, is an
    /// error.
    fn read_exact_at(&self, offset: u64, buf: &mut [u8]) -> io::Result<()> {
        use std::sync::atomic::Ordering;
        if self.changed.load(Ordering::Acquire) {
            return Err(changed_error(&self.path, "an earlier read found it changed"));
        }
        let mut filled = 0;
        while filled < buf.len() {
            match self.pread(offset + filled as u64, &mut buf[filled..]) {
                Ok(0) => {
                    self.changed.store(true, Ordering::Release);
                    return Err(changed_error(
                        &self.path,
                        &format!("it ends before byte {}", offset + filled as u64),
                    ));
                },
                Ok(n) => filled += n,
                Err(e) if e.kind() == io::ErrorKind::Interrupted => {},
                Err(e) => return Err(e),
            }
        }
        // Checked after the read, so a change made while reading is seen.
        self.check_unchanged()
    }

    /// An error once a read has found the file changed.
    fn ensure_not_found_changed(&self) -> io::Result<()> {
        if self.changed.load(std::sync::atomic::Ordering::Acquire) {
            return Err(changed_error(&self.path, "an earlier read found it changed"));
        }
        Ok(())
    }

    /// Block `index`, from the cache or read into it.
    fn block(&self, index: u64) -> io::Result<Arc<[u8]>> {
        self.ensure_not_found_changed()?;
        if let Some(block) = self.cache.lock_or_recover().get(index) {
            return Ok(block);
        }
        let start = index * BLOCK_SIZE as u64;
        let n = usize::try_from(self.len.saturating_sub(start).min(BLOCK_SIZE as u64))
            .unwrap_or(BLOCK_SIZE);
        let mut buf = vec![0u8; n];
        self.read_exact_at(start, &mut buf)?;
        let block: Arc<[u8]> = buf.into();
        self.cache
            .lock_or_recover()
            .insert(index, Arc::clone(&block));
        Ok(block)
    }

}

/// The least recently used blocks, at most `capacity` of them.
#[cfg(not(target_arch = "wasm32"))]
struct BlockCache {
    capacity: usize,
    /// `(block index, its bytes, the tick of its last use)`.
    entries: Vec<(u64, Arc<[u8]>, u64)>,
    tick: u64,
}

#[cfg(not(target_arch = "wasm32"))]
impl BlockCache {

    fn get(&mut self, index: u64) -> Option<Arc<[u8]>> {
        self.tick += 1;
        let tick = self.tick;
        let entry = self.entries.iter_mut().find(|(i, _, _)| *i == index)?;
        entry.2 = tick;
        Some(Arc::clone(&entry.1))
    }

    fn insert(&mut self, index: u64, block: Arc<[u8]>) {
        self.tick += 1;
        if let Some(entry) = self.entries.iter_mut().find(|(i, _, _)| *i == index) {
            *entry = (index, block, self.tick);
            return;
        }
        if self.entries.len() >= self.capacity {
            if let Some(oldest) = self
                .entries
                .iter()
                .enumerate()
                .min_by_key(|(_, (_, _, used))| *used)
                .map(|(at, _)| at)
            {
                self.entries.swap_remove(oldest);
            }
        }
        self.entries.push((index, block, self.tick));
    }

    #[cfg(test)]
    fn bytes(&self) -> usize {
        self.entries.iter().map(|(_, b, _)| b.len()).sum()
    }
}

/// A position in a [`FileSource`], read through its block cache.
#[cfg(not(target_arch = "wasm32"))]
pub(crate) struct FileCursor {
    file: Arc<FileSource>,
    /// The document's length: a prefix of the file, or all of it.
    len: u64,
    pos: u64,
    /// The block the position was last served from, and where it starts.
    block: Option<(u64, Arc<[u8]>)>,
}

#[cfg(not(target_arch = "wasm32"))]
impl FileCursor {
    fn new(file: Arc<FileSource>, len: u64) -> Self {
        Self {
            file,
            len,
            pos: 0,
            block: None,
        }
    }

    /// Whether the held block holds the byte at the position.
    fn block_covers_pos(&self) -> bool {
        self.block
            .as_ref()
            .is_some_and(|(start, b)| self.pos >= *start && self.pos < *start + b.len() as u64)
    }
}

#[cfg(not(target_arch = "wasm32"))]
impl Read for FileCursor {
    /// Fills `buf` as far as the document goes, as a reader over memory
    /// does: a short count means the end of the document, not of a block.
    fn read(&mut self, buf: &mut [u8]) -> io::Result<usize> {
        let mut filled = 0;
        while filled < buf.len() && self.pos < self.len {
            let want = buf.len() - filled;
            if want >= BLOCK_SIZE && !self.block_covers_pos() {
                // A read of a block or more goes to the file directly, so a
                // large stream does not cycle the cache.
                let n = usize::try_from((self.len - self.pos).min(want as u64)).unwrap_or(want);
                self.file
                    .read_exact_at(self.pos, &mut buf[filled..filled + n])?;
                self.pos += n as u64;
                filled += n;
                continue;
            }
            let available = self.fill_buf()?;
            let n = available.len().min(want);
            buf[filled..filled + n].copy_from_slice(&available[..n]);
            self.consume(n);
            filled += n;
        }
        Ok(filled)
    }
}

#[cfg(not(target_arch = "wasm32"))]
impl Seek for FileCursor {
    fn seek(&mut self, pos: SeekFrom) -> io::Result<u64> {
        let target = match pos {
            SeekFrom::Start(n) => Some(n),
            SeekFrom::End(d) => self.len.checked_add_signed(d),
            SeekFrom::Current(d) => self.pos.checked_add_signed(d),
        };
        match target {
            Some(n) => {
                self.pos = n;
                Ok(n)
            },
            None => Err(io::Error::new(
                io::ErrorKind::InvalidInput,
                "invalid seek to a negative or overflowing position",
            )),
        }
    }

    fn stream_position(&mut self) -> io::Result<u64> {
        Ok(self.pos)
    }
}

#[cfg(not(target_arch = "wasm32"))]
impl BufRead for FileCursor {
    fn fill_buf(&mut self) -> io::Result<&[u8]> {
        // Not even the block already held is served once the file is found
        // changed.
        self.file.ensure_not_found_changed()?;
        if self.pos >= self.len {
            return Ok(&[]);
        }
        if !self.block_covers_pos() {
            let index = self.pos / BLOCK_SIZE as u64;
            let block = self.file.block(index)?;
            self.block = Some((index * BLOCK_SIZE as u64, block));
        }
        let (start, block) = self.block.as_ref().expect("a block covers the position");
        let from = (self.pos - start) as usize;
        let to = usize::try_from((self.len - start).min(block.len() as u64)).unwrap_or(block.len());
        Ok(&block[from..to])
    }

    fn consume(&mut self, amt: usize) {
        self.pos = self.pos.saturating_add(amt as u64);
    }
}

#[cfg(all(test, not(target_arch = "wasm32")))]
mod tests {
    use super::*;

    /// A file of `len` bytes, each byte its offset's low byte mixed with
    /// its block, so a byte read from the wrong place is a different byte.
    fn patterned(len: usize) -> (tempfile::NamedTempFile, Vec<u8>) {
        let bytes: Vec<u8> = (0..len)
            .map(|i| (i as u8) ^ ((i / BLOCK_SIZE) as u8).wrapping_mul(31))
            .collect();
        let mut file = tempfile::NamedTempFile::new().expect("temp file");
        std::io::Write::write_all(&mut file, &bytes).expect("write");
        (file, bytes)
    }

}
