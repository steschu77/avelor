//! Writing a ZIP file, its files stored as they are, uncompressed.
//! * https://pkware.cachefly.net/webdocs/casestudies/APPNOTE.TXT
//!
//! Without ZIP64: at most 65,535 files and 4 GB.

use std::io::Write;

use crate::datetime::DateTime;
use crate::error::{Error, Result};

/// The version that reads it: 1.0, stored files.
const VERSION: u16 = 10;
/// Its names are UTF-8.
const UTF_8: u16 = 1 << 11;
const STORED: u16 = 0;

// ----------------------------------------------------------------------------
/// A ZIP file being written to `out`; without `finish` it has no directory,
/// and nothing reads it.
pub struct Writer<W: Write> {
    out: W,
    /// How many bytes are written.
    at: u32,
    /// The directory's records so far, which `finish` writes at the end.
    directory: Vec<u8>,
    files: u16,
}

impl<W: Write> Writer<W> {
    // ------------------------------------------------------------------------
    pub fn new(out: W) -> Self {
        Self {
            out,
            at: 0,
            directory: Vec::new(),
            files: 0,
        }
    }

    // ------------------------------------------------------------------------
    /// Add the file `name`, its folders before it with `/`, which was changed
    /// at `modified`, a local time, as a ZIP has no zones.
    pub fn add(&mut self, name: &str, modified: DateTime, bytes: &[u8]) -> Result<()> {
        let files = self.files.checked_add(1).ok_or_else(too_large)?;
        let size = u32::try_from(bytes.len()).map_err(|_| too_large())?;
        let name_size = u16::try_from(name.len()).map_err(|_| too_large())?;
        let (date, time) = dos_time(modified);

        // What the file's own header and its record in the directory share.
        let mut shared = Vec::new();
        for field in [VERSION, UTF_8, STORED, time, date] {
            shared.extend(field.to_le_bytes());
        }
        for field in [crc32(bytes), size, size] {
            shared.extend(field.to_le_bytes());
        }
        shared.extend(name_size.to_le_bytes());
        shared.extend(0u16.to_le_bytes()); // extra field

        let start = self.at;
        self.write(&[b"PK\x03\x04", &shared, name.as_bytes(), bytes])?;

        self.directory.extend(b"PK\x01\x02");
        self.directory.extend(VERSION.to_le_bytes()); // made by
        self.directory.extend(shared);
        // comment, disk, internal attributes; external attributes
        self.directory.extend([0; 2 + 2 + 2 + 4]);
        self.directory.extend(start.to_le_bytes());
        self.directory.extend(name.as_bytes());
        self.files = files;
        Ok(())
    }

    // ------------------------------------------------------------------------
    /// Write the directory, and give back what was written to.
    pub fn finish(mut self) -> Result<W> {
        let start = self.at;
        let directory = std::mem::take(&mut self.directory);
        let size = u32::try_from(directory.len()).map_err(|_| too_large())?;
        let files = self.files.to_le_bytes();
        self.write(&[
            &directory,
            b"PK\x05\x06",
            &[0; 2 + 2], // disks
            &files,
            &files,
            &size.to_le_bytes(),
            &start.to_le_bytes(),
            &[0; 2], // comment
        ])?;
        self.out.flush()?;
        Ok(self.out)
    }

    // ------------------------------------------------------------------------
    /// Write `parts`, or nothing if the file would pass its limit.
    fn write(&mut self, parts: &[&[u8]]) -> Result<()> {
        let size = parts.iter().map(|part| part.len() as u64).sum::<u64>();
        let at = u32::try_from(u64::from(self.at) + size).map_err(|_| too_large())?;
        for part in parts {
            self.out.write_all(part)?;
        }
        self.at = at;
        Ok(())
    }
}

// ----------------------------------------------------------------------------
fn too_large() -> Error {
    Error::Unsupported {
        what: "a ZIP file of more than 65,535 files or 4 GB".to_string(),
    }
}

// ----------------------------------------------------------------------------
/// `time` as MS-DOS has it, the date and the time: in steps of two seconds,
/// from 1980 to 2107, the nearest day for one out of them.
fn dos_time(time: DateTime) -> (u16, u16) {
    let (year, month, day) = time.date.to_ymd();
    let month: i32 = month.into();
    let (hour, minute, second) = time.time.map_or((0, 0, 0), |time| time.to_hms());
    match year {
        ..1980 => (1 << 5 | 1, 0),
        1980..=2107 => (
            ((year - 1980) << 9 | month << 5 | day) as u16,
            (hour << 11 | minute << 5 | (second / 2)) as u16,
        ),
        _ => (127 << 9 | 12 << 5 | 31, 0),
    }
}

// ----------------------------------------------------------------------------
/// The CRC-32 of each byte alone, its polynomial reflected.
const CRC_TABLE: [u32; 256] = {
    let mut table = [0; 256];
    let mut byte = 0;
    while byte < 256 {
        let mut crc = byte as u32;
        let mut bit = 0;
        while bit < 8 {
            crc = crc >> 1 ^ if crc & 1 == 1 { 0xedb8_8320 } else { 0 };
            bit += 1;
        }
        table[byte] = crc;
        byte += 1;
    }
    table
};

// ----------------------------------------------------------------------------
fn crc32(bytes: &[u8]) -> u32 {
    !bytes.iter().fold(!0, |crc, byte| {
        crc >> 8 ^ CRC_TABLE[usize::from(crc as u8 ^ byte)]
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    // ------------------------------------------------------------------------
    fn at(year: i32, hour: u32) -> DateTime {
        DateTime::from_ymd_hms(year, 1, 2, hour, 30, 9).unwrap()
    }

    // ------------------------------------------------------------------------
    #[test]
    fn a_checksum_is_the_one_every_zip_has() {
        // The check value of CRC-32/ISO-HDLC.
        assert_eq!(crc32(b"123456789"), 0xcbf4_3926);
        assert_eq!(crc32(b""), 0);
    }

    // ------------------------------------------------------------------------
    /// Byte for byte as Python's `zipfile` writes the same file, but for the
    /// version, who made it and its attributes.
    #[test]
    fn a_file_is_stored_between_its_header_and_the_directory() {
        let mut zip = Writer::new(Vec::new());
        zip.add("a/\u{e9}.md", at(2027, 14), b"123456789").unwrap();
        let bytes = zip.finish().unwrap();

        let shared =
            b"\x0a\0\0\x08\0\0\xc4\x73\x22\x5e\x26\x39\xf4\xcb\x09\0\0\0\x09\0\0\0\x07\0\0\0";
        let mut expected = b"PK\x03\x04".to_vec();
        expected.extend(shared);
        expected.extend(b"a/\xc3\xa9.md123456789");
        assert_eq!(expected.len(), 46);
        expected.extend(b"PK\x01\x02\x0a\0");
        expected.extend(shared);
        expected.extend([0; 14]);
        expected.extend(b"a/\xc3\xa9.md");
        expected.extend(b"PK\x05\x06\0\0\0\0\x01\0\x01\0\x35\0\0\0\x2e\0\0\0\0\0");
        assert_eq!(bytes, expected);
    }

    // ------------------------------------------------------------------------
    #[test]
    fn a_time_out_of_range_is_the_nearest_day() {
        assert_eq!(dos_time(at(1970, 1)), (0x0021, 0));
        assert_eq!(dos_time(at(2200, 1)), (0xff9f, 0));
    }

    // ------------------------------------------------------------------------
    #[test]
    fn more_files_than_a_zip_counts_are_refused() {
        let mut zip = Writer::new(std::io::sink());
        for _ in 0..u16::MAX {
            zip.add("a", at(2027, 1), b"").unwrap();
        }
        let refused = zip.add("a", at(2027, 1), b"");
        assert!(matches!(refused, Err(Error::Unsupported { .. })));
        zip.finish().unwrap();
    }

    // ------------------------------------------------------------------------
    #[test]
    fn nothing_is_written_past_the_limit() {
        let mut zip = Writer::new(Vec::new());
        zip.at = u32::MAX - 10;
        let refused = zip.add("a", at(2027, 1), b"");
        assert!(matches!(refused, Err(Error::Unsupported { .. })));
        assert!(zip.out.is_empty() && zip.directory.is_empty());
    }
}
