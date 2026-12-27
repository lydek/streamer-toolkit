//! Reading an imported song list: an Excel workbook (every sheet) or a CSV file (UTF-8, with or without a BOM).

use std::io::Cursor;

use calamine::{Data, DataRef, Reader, Xlsx, XlsxError};

use crate::domain::Sheet;

/// The file's size is capped at the route; this caps the rows read per sheet.
const ROWS_MAX: usize = 20_000;
/// The cells held of a workbook, blank ones before a row's last included; the sheet that goes over it is not read. A row
/// counts as one more, and a text as one more for each time it fills a cell's own size: a small file can repeat a long
/// text, or put one cell far down in many sheets.
const CELLS_MAX: usize = 4_000_000;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Format {
    Xlsx,
    Csv,
}

/// The sheets of the file; `None` when it cannot be read as `format`.
pub(crate) fn read(bytes: &[u8], format: Format) -> Option<Vec<Sheet>> {
    match format {
        Format::Csv => read_csv(bytes).map(|sheet| vec![sheet]),
        Format::Xlsx => read_xlsx(bytes, CELLS_MAX),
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

fn read_xlsx(bytes: &[u8], cells_max: usize) -> Option<Vec<Sheet>> {
    let mut book: Xlsx<_> = Xlsx::new(Cursor::new(bytes)).ok()?;
    let mut sheets = Vec::new();
    let mut left = cells_max;
    for name in book.sheet_names() {
        let sheet = read_worksheet(&mut book, &name, &mut left).unwrap_or_else(|| Sheet {
            unreadable: true,
            ..Sheet::default()
        });
        sheets.push(Sheet {
            name: Some(name),
            ..sheet
        });
    }
    Some(sheets)
}

/// The sheet's rows from its first one on, each up to its last cell with data. The library's own rectangle over all of
/// them takes gigabytes for a few thousand songs and one stray cell in the last column. A sheet that was read takes its
/// part off `left`.
fn read_worksheet(book: &mut Xlsx<Cursor<&[u8]>>, name: &str, left: &mut usize) -> Option<Sheet> {
    let mut sheet = Sheet::default();
    let mut reader = match book.worksheet_cells_reader(name) {
        Ok(reader) => reader,
        // A chart's own sheet holds no cells. A worksheet cut short before its cells is damaged.
        Err(XlsxError::NotAWorksheet(kind)) if kind != "worksheet" => return Some(sheet),
        Err(_) => return None,
    };
    let mut held = 0;
    while let Some(cell) = reader.next_cell().ok()? {
        let (row, column) = cell.get_position();
        let (row, column) = (row as usize, column as usize);
        if matches!(cell.get_value(), DataRef::Empty) {
            continue;
        }
        if row >= ROWS_MAX {
            sheet.truncated = true;
            continue;
        }
        let text = Data::from(cell.get_value().clone()).to_string();
        let width = sheet.rows.get(row).map_or(0, Vec::len);
        held += (row + 1).saturating_sub(sheet.rows.len())
            + (column + 1).saturating_sub(width)
            + text.len() / size_of::<String>();
        if held > *left {
            return None;
        }
        if sheet.rows.len() <= row {
            sheet.rows.resize(row + 1, Vec::new());
        }
        let cells = &mut sheet.rows[row];
        if cells.len() <= column {
            cells.resize(column + 1, String::new());
        }
        cells[column] = text;
    }
    if sheet.truncated {
        held += ROWS_MAX - sheet.rows.len();
        if held > *left {
            return None;
        }
        sheet.rows.resize(ROWS_MAX, Vec::new());
    }
    *left -= held;
    Some(sheet)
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

    /// `testdata/far-cells.xlsx`: three rows with one cell in the last column Excel has, 250 rows with one there each, and
    /// two sheets of 130 such rows, which only together are too much.
    #[test]
    fn a_far_cell_widens_its_own_row_only_and_a_sheet_full_of_them_is_refused() {
        let sheets = read(include_bytes!("testdata/far-cells.xlsx"), Format::Xlsx).unwrap();
        let widths: Vec<_> = sheets[0].rows.iter().map(Vec::len).collect();
        assert_eq!(widths, [16_384, 2, 1]);
        assert_eq!(sheets[0].rows[1], ["first", "someone"]);
        assert!(!sheets[0].unreadable && !sheets[0].truncated);
        assert_eq!(sheets[1].name.as_deref(), Some("wide"));
        assert!(sheets[1].unreadable && sheets[1].rows.is_empty());
        assert_eq!((sheets[2].rows.len(), sheets[2].unreadable), (130, false));
        assert!(sheets[3].unreadable && sheets[3].rows.is_empty());
    }

    /// `testdata/heavy.xlsx`: a sheet cut short before its cells, one with its only cell on row 900, one repeating a text
    /// of 2,400 bytes ten times, one with a single short cell, and one with its only cell past the last row read.
    #[test]
    fn far_rows_and_repeated_texts_count_and_a_sheet_cut_short_is_told() {
        let read = |max| {
            let sheets = read_xlsx(include_bytes!("testdata/heavy.xlsx"), max).unwrap();
            let unread: Vec<_> = sheets.iter().map(|s| s.unreadable).collect();
            unread
        };
        assert_eq!(read(CELLS_MAX), [true, false, false, false, false]);
        // 901 for the far row, 1,020 for the texts, 20,000 for the rows up to the cut.
        assert_eq!(read(21_950), [true, false, false, false, false]);
        assert_eq!(read(1_950), [true, false, false, false, true]);
        assert_eq!(read(1_500), [true, false, true, false, true]);
        assert_eq!(read(500), [true, true, true, false, true]);
    }
}
