//! Files the modules copy in.

use std::{
    fs,
    io::{self, Write as _},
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
