//! Files the modules copy in and serve.

use std::{
    fs,
    io::{self, Read as _, Seek as _, Write as _},
    path::Path,
};

/// Writes a new file; a write that fails partway (a full disk) leaves nothing behind. A file already there is an
/// error, and stays as it is.
pub fn write_new(path: &Path, bytes: &[u8]) -> io::Result<()> {
    // Closed by the end of this line: Windows keeps the name of a file removed while it is open.
    let written = fs::File::create_new(path)?.write_all(bytes);
    if written.is_err() {
        let _ = fs::remove_file(path);
    }
    written
}

/// The most bytes one range request is answered with.
const RANGE_MAX: u64 = 1024 * 1024;

/// One `bytes=` range as `[start, end)` within `size`; `None` when it cannot be served.
// shortcut: a single range only, which is what browsers ask for when playing media.
fn byte_range(value: &str, size: u64) -> Option<(u64, u64)> {
    let (first, last) = value.strip_prefix("bytes=")?.split_once('-')?;
    let (start, end) = match (first.parse::<u64>(), last.parse::<u64>()) {
        // The last `n` bytes.
        (Err(_), Ok(n)) if first.is_empty() => (size.saturating_sub(n), size),
        (Ok(start), Err(_)) if last.is_empty() => (start, size),
        (Ok(start), Ok(last)) => (start, last.saturating_add(1).min(size)),
        _ => return None,
    };
    (start < end).then_some((start, end))
}

/// What to answer a request for a file with.
pub struct FilePart {
    pub bytes: Vec<u8>,
    /// The `Content-Range` of a partial answer; `None`: the whole file.
    pub content_range: Option<String>,
}

pub enum PartError {
    /// No file, or it cannot be read.
    NotFound,
    /// A range that cannot be served; carries the `Content-Range` that says the file's size.
    Unsatisfiable(String),
}

/// The file at `path`, or the piece `range` (a `Range` header) asks for. A range is answered in pieces of at most
/// 1 MiB, so a large file is never read whole for one; the player asks again. Blocks on the disk.
pub fn read_part(path: &Path, range: Option<&str>) -> Result<FilePart, PartError> {
    let unread = |_| PartError::NotFound;
    let mut file = fs::File::open(path).map_err(unread)?;
    let size = file.metadata().map_err(unread)?.len();
    let range = match range {
        None => None,
        Some(value) => {
            let (start, end) = byte_range(value, size)
                .ok_or_else(|| PartError::Unsatisfiable(format!("bytes */{size}")))?;
            Some((start, end.min(start.saturating_add(RANGE_MAX))))
        }
    };
    let (start, end) = range.unwrap_or((0, size));
    let mut bytes = Vec::new();
    file.seek(io::SeekFrom::Start(start)).map_err(unread)?;
    file.take(end - start)
        .read_to_end(&mut bytes)
        .map_err(unread)?;
    Ok(FilePart {
        bytes,
        content_range: range.map(|(start, end)| format!("bytes {start}-{}/{size}", end - 1)),
    })
}
