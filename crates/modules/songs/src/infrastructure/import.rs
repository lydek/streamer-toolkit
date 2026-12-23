//! Reading an imported song list: an Excel workbook (every sheet) or a CSV file (UTF-8, with or without a BOM).

use std::io::Cursor;

use calamine::{Reader, Xlsx};

use crate::domain::Sheet;

/// The file's size is capped at the route; this caps the rows read per sheet.
const ROWS_MAX: usize = 20_000;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Format {
    Xlsx,
    Csv,
}

/// The sheets of the file; `None` when it cannot be read as `format`.
pub(crate) fn read(bytes: &[u8], format: Format) -> Option<Vec<Sheet>> {
    match format {
        Format::Csv => read_csv(bytes).map(|sheet| vec![sheet]),
        Format::Xlsx => read_xlsx(bytes),
    }
}

fn read_csv(bytes: &[u8]) -> Option<Sheet> {
    let bytes = bytes.strip_prefix(b"\xEF\xBB\xBF").unwrap_or(bytes);
    std::str::from_utf8(bytes).ok()?;
    let mut reader = csv::ReaderBuilder::new()
        .has_headers(false)
        .flexible(true)
        .from_reader(bytes);
    let mut sheet = Sheet::default();
    // The reader drops blank lines, which a spreadsheet numbers: newlines are counted up to each record's start,
    // less those inside quoted cells.
    let (mut seen, mut newlines, mut in_cells) = (0, 0, 0);
    for record in reader.records() {
        let record = record.ok()?;
        let mut start = usize::try_from(record.position()?.byte()).ok()?;
        while matches!(bytes.get(start), Some(b'\r' | b'\n')) {
            start += 1;
        }
        newlines += line_breaks(bytes.get(seen..start)?);
        seen = start;
        let at = newlines.saturating_sub(in_cells);
        if at >= ROWS_MAX {
            sheet.truncated = true;
            break;
        }
        sheet.rows.resize(at.max(sheet.rows.len()), Vec::new());
        in_cells += record
            .iter()
            .map(|c| line_breaks(c.as_bytes()))
            .sum::<usize>();
        sheet.rows.push(record.iter().map(str::to_owned).collect());
    }
    Some(sheet)
}

/// LF, CRLF and a CR alone each break a line once, as the reader takes them.
fn line_breaks(bytes: &[u8]) -> usize {
    let returns = bytes
        .iter()
        .enumerate()
        .filter(|(i, b)| **b == b'\r' && bytes.get(i + 1) != Some(&b'\n'));
    returns.count() + bytes.iter().filter(|b| **b == b'\n').count()
}

fn read_xlsx(bytes: &[u8]) -> Option<Vec<Sheet>> {
    let mut book: Xlsx<_> = Xlsx::new(Cursor::new(bytes)).ok()?;
    let mut sheets = Vec::new();
    for name in book.sheet_names() {
        let Ok(range) = book.worksheet_range(&name) else {
            sheets.push(Sheet {
                name: Some(name),
                unreadable: true,
                ..Sheet::default()
            });
            continue;
        };
        // The range starts at the first cell with data; the rows above it still count.
        let above = range.start().map_or(0, |(row, _)| row as usize);
        let rows = std::iter::repeat_n(Vec::new(), above.min(ROWS_MAX))
            .chain(
                range
                    .rows()
                    .map(|row| row.iter().map(|cell| cell.to_string()).collect()),
            )
            .take(ROWS_MAX)
            .collect();
        sheets.push(Sheet {
            name: Some(name),
            rows,
            truncated: above + range.height() > ROWS_MAX,
            unreadable: false,
        });
    }
    Some(sheets)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn csv_with_a_bom_and_quotes_reads_as_rows() {
        let file = "\u{FEFF}歌名,歌手\n\"晴天\",周杰倫\n\"Hello, World\",\n".as_bytes();
        let sheets = read(file, Format::Csv).unwrap();
        assert_eq!(sheets.len(), 1);
        assert_eq!(sheets[0].name, None);
        assert_eq!(sheets[0].rows[0], ["歌名", "歌手"]);
        assert_eq!(sheets[0].rows[2], ["Hello, World", ""]);
    }

    #[test]
    fn csv_rows_keep_their_spreadsheet_numbers_and_a_cut_is_told() {
        let file = b"\r\ntitle\r\n\r\n\"two\nlines\"\r\n\r\n\r\nlast";
        let sheet = read(file, Format::Csv).unwrap().remove(0);
        let filled: Vec<usize> = (0..sheet.rows.len())
            .filter(|i| !sheet.rows[*i].is_empty())
            .collect();
        assert_eq!(filled, [1, 3, 6]);
        assert!(!sheet.truncated);

        // A CR alone ends a row too.
        let sheet = read(b"title\r\r\"two\rlines\"\rlast", Format::Csv)
            .unwrap()
            .remove(0);
        assert_eq!(sheet.rows.len(), 4);
        assert_eq!(sheet.rows[3], ["last"]);
        assert!(read("a\r".repeat(ROWS_MAX + 1).as_bytes(), Format::Csv).unwrap()[0].truncated);

        let long = "a\n".repeat(ROWS_MAX + 1);
        let sheet = read(long.as_bytes(), Format::Csv).unwrap().remove(0);
        assert_eq!((sheet.rows.len(), sheet.truncated), (ROWS_MAX, true));
    }

    /// `testdata/sheets.xlsx`: a sheet that starts on row 3, a damaged one, and one with its only cell on row 20001.
    #[test]
    fn workbook_rows_keep_their_numbers_and_a_damaged_or_cut_sheet_is_told() {
        let sheets = read(include_bytes!("testdata/sheets.xlsx"), Format::Xlsx).unwrap();
        let [first, damaged, long] = &sheets[..] else {
            panic!("{} sheets", sheets.len());
        };
        assert_eq!(first.name.as_deref(), Some("blank rows first"));
        assert!(first.rows[0].is_empty() && first.rows[1].is_empty());
        assert_eq!(first.rows[2], ["title", "artist"]);
        assert_eq!(first.rows[4][0], "last");
        assert!(!first.unreadable && !first.truncated);
        assert!(damaged.unreadable && damaged.rows.is_empty());
        assert_eq!((long.rows.len(), long.truncated), (ROWS_MAX, true));
        assert!(!long.unreadable);
    }

    #[test]
    fn a_file_that_is_not_what_it_says_is_refused() {
        assert!(read(b"\xFF\xFE\x00broken", Format::Csv).is_none());
        assert!(read(b"not a zip", Format::Xlsx).is_none());
    }
}
