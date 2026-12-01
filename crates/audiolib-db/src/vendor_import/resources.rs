// crates/audiolib-db/src/vendor_import/resources.rs
//! Preflight decompression/XML before calamine can materialize a hostile cell or shared string.
use super::{Result, invalid};
use quick_xml::{Reader, events::Event};
use std::{
    fs::File,
    io::{self, BufRead, BufReader, Read},
    path::Path,
};

pub(super) const TOTAL_DECODED_BYTES: u64 = 512 * 1024 * 1024;

#[derive(Clone, Copy)]
struct Limits {
    entry: u64,
    event: u64,
    cell: u64,
    row: u64,
    shared_text: u64,
}
impl Default for Limits {
    fn default() -> Self {
        Self {
            entry: 256 * 1024 * 1024,
            event: 1024 * 1024,
            cell: 1024 * 1024,
            row: 2 * 1024 * 1024,
            shared_text: 64 * 1024 * 1024,
        }
    }
}

/// Limit consumed bytes rather than trusting central-directory lengths or checking
/// a Vec after allocation. quick-xml must ask this reader before growing any event.
struct Guarded<R> {
    inner: R,
    step: u64,
    entry: u64,
    consumed: u64,
}
impl<R: BufRead> BufRead for Guarded<R> {
    fn fill_buf(&mut self) -> io::Result<&[u8]> {
        let bytes = self.inner.fill_buf()?;
        if bytes.is_empty() {
            return Ok(bytes);
        }
        let allowed = self.step.min(self.entry).min(bytes.len() as u64) as usize;
        if allowed == 0 {
            return Err(io::Error::other(
                "Vendor XML/decompression safety budget exceeded",
            ));
        }
        Ok(&bytes[..allowed])
    }
    fn consume(&mut self, amount: usize) {
        self.inner.consume(amount);
        self.step = self.step.saturating_sub(amount as u64);
        self.entry = self.entry.saturating_sub(amount as u64);
        self.consumed = self.consumed.saturating_add(amount as u64);
    }
}
impl<R: BufRead> Read for Guarded<R> {
    fn read(&mut self, output: &mut [u8]) -> io::Result<usize> {
        if output.is_empty() {
            return Ok(0);
        }
        let input = self.fill_buf()?;
        let length = input.len().min(output.len());
        output[..length].copy_from_slice(&input[..length]);
        self.consume(length);
        Ok(length)
    }
}

fn xml<R: Read>(input: R, entry_limit: u64, mut shared: bool, limits: Limits) -> (Result<()>, u64) {
    let mut guarded = Guarded {
        inner: BufReader::with_capacity(8192, input),
        step: limits.event,
        entry: entry_limit,
        consumed: 0,
    };
    let head = match guarded.fill_buf() {
        Ok(head) => head,
        Err(error) => return (Err(invalid(error)), 0),
    };
    if head.starts_with(&[0xff, 0xfe])
        || head.starts_with(&[0xfe, 0xff])
        || head.starts_with(&[0, b'<'])
        || head.starts_with(&[b'<', 0])
    {
        return (
            Err(invalid("OOXML safety preflight requires UTF-8 XML parts")),
            0,
        );
    }
    let mut reader = Reader::from_reader(guarded);
    let mut buffer = Vec::with_capacity(8192);
    let mut cell_start: Option<u64> = None;
    let mut row_start: Option<u64> = None;
    let mut shared_bytes = 0u64;
    let mut depth = 0u32;
    let result = (|| -> Result<()> {
        loop {
            let before = reader.get_ref().consumed;
            let mut step = limits.event;
            if let Some(start) = cell_start {
                step = step.min(limits.cell.saturating_sub(before.saturating_sub(start)));
            }
            if let Some(start) = row_start {
                step = step.min(limits.row.saturating_sub(before.saturating_sub(start)));
            }
            reader.get_mut().step = step;
            buffer.clear();
            let event = reader
                .read_event_into(&mut buffer)
                .map_err(|error| invalid(format!("Vendor XML safety preflight: {error}")))?;
            match event {
                Event::DocType(_) => {
                    return Err(invalid("Vendor OOXML DTD declarations are refused"));
                }
                Event::Decl(declaration) => {
                    if let Some(encoding) = declaration.encoding() {
                        let encoding = encoding.map_err(invalid)?;
                        if !encoding.eq_ignore_ascii_case(b"utf-8")
                            && !encoding.eq_ignore_ascii_case(b"utf8")
                        {
                            return Err(invalid("OOXML safety preflight requires UTF-8 XML parts"));
                        }
                    }
                }
                Event::Start(tag) => {
                    depth += 1;
                    if depth > 128 {
                        return Err(invalid("Vendor XML nesting exceeds safety budget"));
                    }
                    match tag.local_name().as_ref() {
                        b"sst" => shared = true,
                        b"c" | b"si" => {
                            if cell_start.is_some() {
                                return Err(invalid("Nested OOXML cell/shared-string element"));
                            }
                            cell_start = Some(before);
                        }
                        b"row" => {
                            if row_start.is_some() {
                                return Err(invalid("Nested OOXML row"));
                            }
                            row_start = Some(before);
                        }
                        _ => {}
                    }
                }
                Event::End(tag) => {
                    depth = depth.saturating_sub(1);
                    match tag.local_name().as_ref() {
                        b"c" | b"si" => cell_start = None,
                        b"row" => row_start = None,
                        _ => {}
                    }
                }
                Event::Text(text) if shared => {
                    shared_bytes = shared_bytes.saturating_add(text.len() as u64);
                }
                Event::CData(text) if shared => {
                    shared_bytes = shared_bytes.saturating_add(text.len() as u64);
                }
                Event::Eof => break,
                _ => {}
            }
            if shared_bytes > limits.shared_text {
                return Err(invalid(
                    "Vendor sharedStrings text exceeds 64 MiB safety budget",
                ));
            }
        }
        if cell_start.is_some() || row_start.is_some() || depth != 0 {
            return Err(invalid("Unterminated OOXML cell or row"));
        }
        Ok(())
    })();
    (result, reader.get_ref().consumed)
}

fn archive(path: &Path, total_remaining: &mut u64, limits: Limits) -> Result<()> {
    let mut archive = zip::ZipArchive::new(File::open(path)?).map_err(invalid)?;
    for index in 0..archive.len() {
        let entry = archive.by_index(index).map_err(invalid)?;
        let name = entry.name().to_ascii_lowercase();
        let declared = entry.size();
        let allowed = limits.entry.min(*total_remaining);
        let mut input = BufReader::with_capacity(8192, entry);
        let mut prefix = 0u64;
        loop {
            let head = input.fill_buf().map_err(invalid)?;
            let whitespace = head.iter().take_while(|b| b.is_ascii_whitespace()).count();
            if whitespace == 0 {
                break;
            }
            prefix += whitespace as u64;
            input.consume(whitespace);
            if prefix > limits.event || prefix > allowed {
                *total_remaining = total_remaining.saturating_sub(prefix);
                return Err(invalid(
                    "Vendor ZIP/XML leading whitespace exceeds safety budget",
                ));
            }
        }
        let head = input.fill_buf().map_err(invalid)?;
        let xml_content = head.starts_with(b"<")
            || head.starts_with(b"\xef\xbb\xbf<")
            || head.starts_with(&[0xff, 0xfe])
            || head.starts_with(&[0xfe, 0xff])
            || head.starts_with(&[0, b'<'])
            || head.starts_with(&[b'<', 0]);
        let (result, consumed) = if name.ends_with(".xml") || name.ends_with(".rels") || xml_content
        {
            let (result, count) = xml(
                input,
                allowed - prefix,
                name.ends_with("sharedstrings.xml"),
                limits,
            );
            (result, count + prefix)
        } else {
            let mut guarded = Guarded {
                inner: input,
                step: (allowed - prefix).saturating_add(1),
                entry: (allowed - prefix).saturating_add(1),
                consumed: 0,
            };
            let result = io::copy(&mut guarded, &mut io::sink());
            let count = guarded.consumed + prefix;
            match result {
                Ok(_) if count <= allowed => (Ok(()), count),
                Ok(_) => (
                    Err(invalid("Vendor ZIP decompression safety budget exceeded")),
                    count,
                ),
                Err(error) => (Err(invalid(error)), count),
            }
        };
        *total_remaining = total_remaining.saturating_sub(consumed);
        result?;
        if consumed != declared {
            return Err(invalid(
                "Vendor ZIP declared size differs from actual decoded bytes",
            ));
        }
    }
    Ok(())
}

pub(super) fn preflight(path: &Path, total_remaining: &mut u64) -> Result<()> {
    archive(path, total_remaining, Limits::default())
}

/// Maximum dense cell grid (`height * width`) admitted per BIFF worksheet before
/// `calamine::Xls` allocates `Vec<Cell>` / `Range<Data>`. Prevents a tiny sparse
/// `(0, 0) + (65535, 255)` `.xls` sheet from triggering a multi-hundred-MiB OOM.
const MAX_XLS_SHEET_CELLS: u64 = 2_000_000;
/// Maximum cumulative dense cell grid across all worksheets in one `.xls` workbook.
const MAX_XLS_WORKBOOK_CELLS: u64 = 4_000_000;

fn le_u16(bytes: &[u8]) -> u16 {
    u16::from_le_bytes([bytes[0], bytes[1]])
}

fn le_u32(bytes: &[u8]) -> u32 {
    u32::from_le_bytes([bytes[0], bytes[1], bytes[2], bytes[3]])
}

fn le_u64(bytes: &[u8]) -> u64 {
    u64::from_le_bytes([
        bytes[0], bytes[1], bytes[2], bytes[3], bytes[4], bytes[5], bytes[6], bytes[7],
    ])
}

fn read_cfb_chain<'a>(
    start: u32,
    fat: &[u32],
    limit: usize,
    read_sector: impl Fn(u32) -> Result<&'a [u8]>,
) -> Result<Vec<u8>> {
    const RESERVED_SECTORS: u32 = 0xFFFF_FFFA;
    let mut out = Vec::new();
    let mut sector = start;
    let mut steps = 0usize;
    while sector < RESERVED_SECTORS && out.len() < limit {
        steps += 1;
        if steps > fat.len().saturating_add(1) {
            return Err(invalid("BIFF compound file contains a cyclic sector chain"));
        }
        let slice = read_sector(sector)?;
        let take = slice.len().min(limit - out.len());
        out.extend_from_slice(&slice[..take]);
        sector = *fat
            .get(sector as usize)
            .ok_or_else(|| invalid("BIFF sector chain points outside FAT"))?;
    }
    Ok(out)
}

fn extract_cfb_workbook(data: &[u8]) -> Result<Vec<u8>> {
    const RESERVED_SECTORS: u32 = 0xFFFF_FFFA;
    const DIFSECT: u32 = 0xFFFF_FFFC;
    if data.len() < 512 || &data[0..8] != b"\xD0\xCF\x11\xE0\xA1\xB1\x1A\xE1" {
        return Err(invalid("Invalid BIFF compound file header"));
    }
    let version = le_u16(&data[26..28]);
    let sector_size: usize = match le_u16(&data[30..32]) {
        0x0009 => 512,
        0x000C => 4096,
        _ => return Err(invalid("Unsupported BIFF compound file sector size")),
    };
    if data.len() < sector_size || le_u16(&data[32..34]) != 0x0006 {
        return Err(invalid("Invalid BIFF compound file geometry"));
    }
    let dir_start = le_u32(&data[48..52]);
    let mini_fat_start = le_u32(&data[60..64]);
    let mini_fat_len = le_u32(&data[64..68]) as usize;
    let mut difat_start = le_u32(&data[68..72]);
    let total_sectors = data.len() / sector_size;
    let sector_slice = |id: u32| -> Result<&[u8]> {
        let start = (id as usize)
            .checked_add(1)
            .and_then(|n| n.checked_mul(sector_size))
            .ok_or_else(|| invalid("BIFF sector offset overflow"))?;
        if start >= data.len() {
            return Err(invalid("BIFF sector points past end of file"));
        }
        let end = start.saturating_add(sector_size).min(data.len());
        Ok(&data[start..end])
    };
    let mut difat: Vec<u32> = data[76..512].chunks_exact(4).map(le_u32).collect();
    let mut difat_steps = 0usize;
    while difat_start < RESERVED_SECTORS {
        difat_steps += 1;
        if difat_steps > total_sectors {
            return Err(invalid("BIFF DIFAT chain is cyclic"));
        }
        let sector = sector_slice(difat_start)?;
        if sector.len() < 4 {
            return Err(invalid("Truncated BIFF DIFAT sector"));
        }
        let entries = sector.len() / 4;
        for chunk in sector[..(entries - 1) * 4].chunks_exact(4) {
            difat.push(le_u32(chunk));
        }
        difat_start = le_u32(&sector[(entries - 1) * 4..entries * 4]);
    }
    let mut fat = Vec::new();
    for id in difat.into_iter().filter(|id| *id < DIFSECT) {
        let sector = sector_slice(id)?;
        fat.extend(sector.chunks_exact(4).map(le_u32));
        if fat.len() > total_sectors.saturating_add(sector_size / 4) {
            return Err(invalid("BIFF FAT exceeds file size"));
        }
    }
    let dir_bytes = read_cfb_chain(dir_start, &fat, data.len(), sector_slice)?;
    struct DirEntry {
        name: String,
        start: u32,
        len: usize,
    }
    let mut entries = Vec::new();
    for chunk in dir_bytes.chunks_exact(128) {
        let name_len = (le_u16(&chunk[64..66]) as usize).min(64);
        let units: Vec<u16> = chunk[..name_len - (name_len % 2)]
            .chunks_exact(2)
            .map(le_u16)
            .collect();
        let mut name = String::from_utf16_lossy(&units);
        while name.ends_with('\0') {
            name.pop();
        }
        let start = le_u32(&chunk[116..120]);
        let len = if version == 3 {
            le_u32(&chunk[120..124]) as usize
        } else {
            usize::try_from(le_u64(&chunk[120..128])).unwrap_or(usize::MAX)
        };
        entries.push(DirEntry { name, start, len });
    }
    let root = entries
        .first()
        .ok_or_else(|| invalid("BIFF compound file has no root directory"))?;
    let workbook = ["Workbook", "Book", "WORKBOOK", "BOOK"]
        .into_iter()
        .find_map(|target| entries.iter().find(|entry| entry.name == target))
        .ok_or_else(|| invalid("BIFF compound file is missing its Workbook stream"))?;
    let stream_len = workbook.len.min(data.len());
    if workbook.len < 4096 && mini_fat_len > 0 {
        let ministream = read_cfb_chain(root.start, &fat, root.len.min(data.len()), sector_slice)?;
        let minifat_bytes = read_cfb_chain(
            mini_fat_start,
            &fat,
            mini_fat_len.saturating_mul(sector_size).min(data.len()),
            sector_slice,
        )?;
        let minifat: Vec<u32> = minifat_bytes.chunks_exact(4).map(le_u32).collect();
        read_cfb_chain(workbook.start, &minifat, stream_len, |id| {
            let start = (id as usize)
                .checked_mul(64)
                .ok_or_else(|| invalid("BIFF mini-sector offset overflow"))?;
            if start >= ministream.len() {
                return Err(invalid("BIFF mini-sector points past end of mini-stream"));
            }
            let end = start.saturating_add(64).min(ministream.len());
            Ok(&ministream[start..end])
        })
    } else {
        read_cfb_chain(workbook.start, &fat, stream_len, sector_slice)
    }
}

fn preflight_xls_workbook(stream: &[u8]) -> Result<()> {
    let mut sheet_positions = Vec::new();
    let mut offset = 0usize;
    while offset + 4 <= stream.len() {
        let typ = le_u16(&stream[offset..offset + 2]);
        let len = le_u16(&stream[offset + 2..offset + 4]) as usize;
        let payload_start = offset + 4;
        let Some(payload_end) = payload_start.checked_add(len) else {
            break;
        };
        if payload_end > stream.len() {
            break;
        }
        let payload = &stream[payload_start..payload_end];
        match typ {
            0x0085 if payload.len() >= 4 => {
                sheet_positions.push(le_u32(&payload[0..4]) as usize);
            }
            0x000A => break,
            _ => {}
        }
        offset = payload_end;
    }

    let mut total_cells: u64 = 0;
    for pos in sheet_positions {
        if pos >= stream.len() {
            return Err(invalid("BIFF worksheet offset points past workbook stream"));
        }
        let mut sheet_cells: u64 = 0;
        let mut min_row = u32::MAX;
        let mut max_row = 0u32;
        let mut min_col = u32::MAX;
        let mut max_col = 0u32;
        let mut any_cell = false;
        let mut observe = |row: u32, col: u32| {
            any_cell = true;
            min_row = min_row.min(row);
            max_row = max_row.max(row);
            min_col = min_col.min(col);
            max_col = max_col.max(col);
        };
        let mut cursor = pos;
        while cursor + 4 <= stream.len() {
            let typ = le_u16(&stream[cursor..cursor + 2]);
            let len = le_u16(&stream[cursor + 2..cursor + 4]) as usize;
            let payload_start = cursor + 4;
            let Some(payload_end) = payload_start.checked_add(len) else {
                break;
            };
            if payload_end > stream.len() {
                break;
            }
            let payload = &stream[payload_start..payload_end];
            match typ {
                0x0200 => {
                    let dims = match payload.len() {
                        10 => Some((
                            u32::from(le_u16(&payload[0..2])),
                            u32::from(le_u16(&payload[2..4])),
                            u32::from(le_u16(&payload[4..6])),
                            u32::from(le_u16(&payload[6..8])),
                        )),
                        14 => Some((
                            le_u32(&payload[0..4]),
                            le_u32(&payload[4..8]),
                            u32::from(le_u16(&payload[8..10])),
                            u32::from(le_u16(&payload[10..12])),
                        )),
                        _ => None,
                    };
                    if let Some((rf, rl, mut cf, cl)) = dims {
                        if cf > 0xFF || cl < cf {
                            cf = 0;
                        }
                        if rl >= 1 && cl >= 1 {
                            if rl <= rf || cl <= cf {
                                return Err(invalid("BIFF worksheet dimensions are invalid"));
                            }
                            let declared = u64::from(rl - rf).saturating_mul(u64::from(cl - cf));
                            if declared > MAX_XLS_SHEET_CELLS {
                                return Err(invalid(
                                    "BIFF worksheet declared cell grid exceeds safety budget",
                                ));
                            }
                            sheet_cells = sheet_cells.max(declared);
                        }
                    }
                }
                0x0203 | 0x0204 | 0x00D6 | 0x0205 | 0x027E | 0x00FD | 0x0006
                    if payload.len() >= 4 =>
                {
                    observe(
                        u32::from(le_u16(&payload[0..2])),
                        u32::from(le_u16(&payload[2..4])),
                    );
                }
                0x00BD if payload.len() >= 6 => {
                    let row = u32::from(le_u16(&payload[0..2]));
                    let first_col = u32::from(le_u16(&payload[2..4]));
                    let last_col = u32::from(le_u16(&payload[payload.len() - 2..]));
                    observe(row, first_col);
                    observe(row, last_col);
                }
                0x000A => break,
                _ => {}
            }
            cursor = payload_end;
        }
        if any_cell {
            let dense =
                u64::from(max_row - min_row + 1).saturating_mul(u64::from(max_col - min_col + 1));
            sheet_cells = sheet_cells.max(dense);
        }
        if sheet_cells > MAX_XLS_SHEET_CELLS {
            return Err(invalid("BIFF worksheet cell grid exceeds safety budget"));
        }
        total_cells = total_cells.saturating_add(sheet_cells);
        if total_cells > MAX_XLS_WORKBOOK_CELLS {
            return Err(invalid("BIFF workbook cell grid exceeds safety budget"));
        }
    }
    Ok(())
}

pub(super) fn preflight_xls(path: &Path, max_file_bytes: u64) -> Result<()> {
    let mut data = Vec::new();
    File::open(path)?
        .take(max_file_bytes.saturating_add(1))
        .read_to_end(&mut data)?;
    if data.len() as u64 > max_file_bytes {
        return Err(invalid("File exceeds input size limit"));
    }
    let workbook = extract_cfb_workbook(&data)?;
    preflight_xls_workbook(&workbook)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::Write;
    fn zip_file(path: &Path, name: &str, body: &[u8]) {
        let mut zip = zip::ZipWriter::new(File::create(path).unwrap());
        zip.start_file(
            name,
            zip::write::SimpleFileOptions::default()
                .compression_method(zip::CompressionMethod::Deflated),
        )
        .unwrap();
        zip.write_all(body).unwrap();
        zip.finish().unwrap();
    }
    fn small() -> Limits {
        Limits {
            entry: 8192,
            event: 1024,
            cell: 1024,
            row: 2048,
            shared_text: 2048,
        }
    }
    #[test]
    fn event_is_limited_before_a_giant_text_buffer_is_allocated() {
        let text = format!(
            "<worksheet><row><c><is><t>{}</t></is></c></row></worksheet>",
            "A".repeat(4096)
        );
        let mut input = text.as_bytes();
        let (result, consumed) = xml(&mut input, 8192, false, small());
        assert!(result.is_err());
        assert!(consumed <= 1100);
    }
    #[test]
    fn rich_text_cannot_reset_the_per_cell_budget() {
        let runs = "<r><t>abcdefgh</t></r>".repeat(100);
        let text = format!("<worksheet><row><c><is>{runs}</is></c></row></worksheet>");
        let (result, consumed) = xml(text.as_bytes(), 8192, false, small());
        assert!(result.is_err());
        assert!(consumed <= 1100);
    }
    #[test]
    fn dtd_is_rejected_and_budget_is_shared_across_archive_members() {
        assert!(
            xml(b"<!DOCTYPE x><x/>".as_slice(), 8192, false, small())
                .0
                .is_err()
        );
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("data.zip");
        zip_file(&path, "data.bin", &[1; 4096]);
        let mut remaining = 1024;
        assert!(archive(&path, &mut remaining, small()).is_err());
        assert_eq!(remaining, 0);
    }
    #[test]
    fn shared_string_aggregate_is_bounded_across_many_small_elements() {
        let text = format!("<sst>{}</sst>", "<si><t>abcdefgh</t></si>".repeat(300));
        assert!(xml(text.as_bytes(), 16384, true, small()).0.is_err());
    }
    #[test]
    fn biff_preflight_rejects_sparse_extreme_coordinate_and_dimension_bombs() {
        fn record(out: &mut Vec<u8>, typ: u16, payload: &[u8]) {
            out.extend_from_slice(&typ.to_le_bytes());
            out.extend_from_slice(&(payload.len() as u16).to_le_bytes());
            out.extend_from_slice(payload);
        }
        // Build a tiny BIFF8 workbook with one sheet containing two cells at (0,0) and (65535,255).
        let mut globals = Vec::new();
        let mut sheet_placeholder = [0u8; 8];
        sheet_placeholder[6] = 1;
        sheet_placeholder[7] = b'S';
        record(&mut globals, 0x0085, &sheet_placeholder);
        record(&mut globals, 0x000A, &[]);
        let sheet_offset = globals.len() as u32;
        globals[4..8].copy_from_slice(&sheet_offset.to_le_bytes());
        let mut sparse = globals.clone();
        record(&mut sparse, 0x027E, &[0, 0, 0, 0, 0, 0, 0, 0, 0, 0]);
        record(
            &mut sparse,
            0x027E,
            &[0xFF, 0xFF, 0xFF, 0x00, 0, 0, 0, 0, 0, 0],
        );
        record(&mut sparse, 0x000A, &[]);
        assert!(preflight_xls_workbook(&sparse).is_err());

        // Dimensions record claiming 65536 x 256 cells is also rejected before allocation.
        let mut dim_bomb = globals.clone();
        let mut dim_payload = [0u8; 14];
        dim_payload[4..8].copy_from_slice(&65536u32.to_le_bytes());
        dim_payload[10..12].copy_from_slice(&256u16.to_le_bytes());
        record(&mut dim_bomb, 0x0200, &dim_payload);
        record(&mut dim_bomb, 0x000A, &[]);
        assert!(preflight_xls_workbook(&dim_bomb).is_err());

        // Normal small sheet passes.
        let mut small_sheet = globals;
        record(&mut small_sheet, 0x027E, &[0, 0, 0, 0, 0, 0, 0, 0, 0, 0]);
        record(&mut small_sheet, 0x027E, &[10, 0, 5, 0, 0, 0, 0, 0, 0, 0]);
        record(&mut small_sheet, 0x000A, &[]);
        assert!(preflight_xls_workbook(&small_sheet).is_ok());
    }
}
