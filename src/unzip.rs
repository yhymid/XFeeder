//! Reads a ZIP file: a release of XFeeder and its source, as GitHub packs
//! them (`update.rs`). No passwords, no parts, no ZIP64: all of it is refused.
//!
//! Names are taken only when they stay below the folder that is unpacked to;
//! links are left out. Each file has to have the length and the checksum that
//! the list of the archive says.

use std::io::Read;
use std::path::{Component, Path, PathBuf};

/// One file of an archive.
#[derive(Debug)]
pub struct Entry<'a> {
    pub name: String,
    /// The length once it is unpacked.
    pub size: u64,
    link: bool,
    packed: &'a [u8],
    method: u16,
    crc: u32,
}

fn number(bytes: &[u8], at: usize, length: usize) -> Option<u64> {
    let part = bytes.get(at..at.checked_add(length)?)?;
    Some(
        part.iter()
            .rev()
            .fold(0, |all, byte| all << 8 | u64::from(*byte)),
    )
}

/// The files of an archive, folders left out.
pub fn entries(archive: &[u8]) -> Result<Vec<Entry<'_>>, String> {
    read(archive).ok_or_else(|| "it is no ZIP file that XFeeder can read".into())
}

fn read(archive: &[u8]) -> Option<Vec<Entry<'_>>> {
    const END: &[u8] = b"PK\x05\x06";
    // The end of the archive, behind which there may be a comment.
    let from = archive.len().saturating_sub(22 + usize::from(u16::MAX));
    let end = from
        + archive[from..]
            .windows(4)
            .rposition(|window| window == END)?;
    let count = number(archive, end + 10, 2)?;
    let mut at = number(archive, end + 16, 4)? as usize;
    let mut out = Vec::new();
    for _ in 0..count {
        if archive.get(at..at + 4)? != b"PK\x01\x02" {
            return None;
        }
        let field = |offset: usize, length: usize| number(archive, at + offset, length);
        let (flags, method) = (field(8, 2)?, field(10, 2)? as u16);
        let (packed, size) = (field(20, 4)? as usize, field(24, 4)?);
        let (name, extra, comment) = (field(28, 2)?, field(30, 2)?, field(32, 2)?);
        let made_by_unix = field(5, 1)? == 3;
        let mode = match made_by_unix {
            true => field(38, 4)? >> 16,
            false => 0,
        };
        let name_end = at + 46 + name as usize;
        let name = std::str::from_utf8(archive.get(at + 46..name_end)?).ok()?;
        // Locked, or longer than the fields can say.
        if flags & 1 != 0 || size == u64::from(u32::MAX) {
            return None;
        }
        let local = field(42, 4)? as usize;
        if archive.get(local..local + 4)? != b"PK\x03\x04" {
            return None;
        }
        let start = local
            + 30
            + number(archive, local + 26, 2)? as usize
            + number(archive, local + 28, 2)? as usize;
        if !name.ends_with('/') {
            out.push(Entry {
                name: name.to_string(),
                size,
                link: mode & 0o170_000 == 0o120_000,
                packed: archive.get(start..start.checked_add(packed)?)?,
                method,
                crc: field(16, 4)? as u32,
            });
        }
        at = name_end + (extra + comment) as usize;
    }
    Some(out)
}

impl Entry<'_> {
    /// What is in the file.
    pub fn unpack(&self) -> Result<Vec<u8>, String> {
        let damaged = || format!("{} in the ZIP file is damaged", self.name);
        // (Never more than it says it is.)
        let mut out = Vec::with_capacity(self.size.min(64 << 20) as usize);
        let most = self.size + 1;
        match self.method {
            0 => self.packed.take(most).read_to_end(&mut out),
            8 => flate2::read::DeflateDecoder::new(self.packed)
                .take(most)
                .read_to_end(&mut out),
            _ => return Err(format!("{} is packed in an unknown way", self.name)),
        }
        .map_err(|_| damaged())?;
        let mut crc = flate2::Crc::new();
        crc.update(&out);
        match out.len() as u64 == self.size && crc.sum() == self.crc {
            true => Ok(out),
            false => Err(damaged()),
        }
    }

    /// Where the file belongs below a folder; `None` for one that would leave
    /// it, and for links.
    fn place(&self) -> Option<PathBuf> {
        let name = Path::new(&self.name);
        let plain = name
            .components()
            .all(|part| matches!(part, Component::Normal(_)));
        (plain && !self.link && !self.name.contains(['\\', '\0'])).then(|| name.to_path_buf())
    }
}

/// Unpacks an archive whose files are all in one folder, as GitHub's source
/// archives are, into `to`, without that folder. `most`: bytes of all files.
pub fn unpack_below(archive: &[u8], to: &Path, most: u64) -> Result<usize, String> {
    let entries = entries(archive)?;
    if entries.iter().map(|entry| entry.size).sum::<u64>() > most {
        return Err("it has more in it than it may".into());
    }
    let mut count = 0;
    for entry in &entries {
        let Some(place) = entry.place() else {
            continue;
        };
        let inner: PathBuf = place.components().skip(1).collect();
        if inner.as_os_str().is_empty() {
            continue;
        }
        let path = to.join(inner);
        let write = || {
            std::fs::create_dir_all(path.parent().unwrap_or(to))?;
            Ok::<_, std::io::Error>(())
        };
        let bytes = entry.unpack()?;
        write()
            .and_then(|()| std::fs::write(&path, bytes))
            .map_err(|error| format!("{}: {error}", path.display()))?;
        count += 1;
    }
    Ok(count)
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;
    use std::io::Write;

    /// A ZIP file with these files; every second one packed.
    pub(crate) fn archive(files: &[(&str, &[u8], u32)]) -> Vec<u8> {
        let (mut out, mut list) = (Vec::new(), Vec::new());
        for (index, (name, bytes, mode)) in files.iter().enumerate() {
            let mut crc = flate2::Crc::new();
            crc.update(bytes);
            let method = (index % 2 * 8) as u16;
            let packed = match method {
                0 => bytes.to_vec(),
                _ => {
                    let level = flate2::Compression::default();
                    let mut packer = flate2::write::DeflateEncoder::new(Vec::new(), level);
                    packer.write_all(bytes).unwrap();
                    packer.finish().unwrap()
                }
            };
            let at = out.len() as u32;
            let mut common = Vec::new();
            common.extend([20, 0, 0, 0]);
            common.extend(method.to_le_bytes());
            common.extend([0; 4]);
            common.extend(crc.sum().to_le_bytes());
            common.extend((packed.len() as u32).to_le_bytes());
            common.extend((bytes.len() as u32).to_le_bytes());
            common.extend((name.len() as u16).to_le_bytes());
            common.extend([0, 0]);
            out.extend(b"PK\x03\x04");
            out.extend(&common);
            out.extend(name.as_bytes());
            out.extend(&packed);
            list.extend(b"PK\x01\x02\x14\x03");
            list.extend(&common);
            list.extend([0; 6]);
            list.extend((mode << 16).to_le_bytes());
            list.extend(at.to_le_bytes());
            list.extend(name.as_bytes());
        }
        let at = out.len() as u32;
        out.extend(&list);
        out.extend(b"PK\x05\x06\0\0\0\0");
        out.extend((files.len() as u16).to_le_bytes());
        out.extend((files.len() as u16).to_le_bytes());
        out.extend((list.len() as u32).to_le_bytes());
        out.extend(at.to_le_bytes());
        out.extend(b"\x05\0hello");
        out
    }

    #[test]
    fn files_come_out_as_they_went_in() {
        let long = b"XFeeder ".repeat(5000);
        let made = archive(&[
            ("a/", b"", 0o40755),
            ("a/XFeeder", &long, 0o100755),
            ("a/b/c.txt", b"text", 0o100644),
            ("a/empty", b"", 0o100644),
        ]);
        let found = entries(&made).unwrap();
        let names: Vec<&str> = found.iter().map(|entry| entry.name.as_str()).collect();
        assert_eq!(names, ["a/XFeeder", "a/b/c.txt", "a/empty"]);
        assert_eq!(found[0].unpack().unwrap(), long);
        assert_eq!(found[1].unpack().unwrap(), b"text");
        assert_eq!(found[2].unpack().unwrap(), b"");

        let dir = std::env::temp_dir().join(format!("xfeeder-unzip-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        assert_eq!(unpack_below(&made, &dir, 1 << 20), Ok(3));
        assert_eq!(std::fs::read(dir.join("b/c.txt")).unwrap(), b"text");
        assert!(unpack_below(&made, &dir, 1000).is_err());
        std::fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn nothing_gets_out_of_the_folder() {
        let made = archive(&[
            ("a/../../up", b"1", 0o100644),
            ("/etc/passwd", b"2", 0o100644),
            ("a/link", b"/etc/passwd", 0o120777),
            ("top", b"3", 0o100644),
            ("a/fine", b"4", 0o100644),
        ]);
        let dir = std::env::temp_dir().join(format!("xfeeder-unzip-out-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        let inner = dir.join("in");
        assert_eq!(unpack_below(&made, &inner, 1000), Ok(1));
        assert!(inner.join("fine").exists() && !dir.join("up").exists());
        std::fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn a_damaged_file_is_told() {
        let made = archive(&[("a", b"abcdef", 0), ("b", &[7; 900], 0)]);
        let mut bad = made.clone();
        let text = |window: &[u8]| window == b"abcdef";
        let at = bad.windows(6).position(text).unwrap();
        bad[at] = b'X';
        assert!(entries(&bad).unwrap()[0].unpack().is_err());
        assert!(entries(b"").is_err() && entries(b"PK\x05\x06").is_err());
        // Cut off anywhere, or with any byte changed: an error, no panic.
        for at in 0..made.len() {
            let _ = entries(&made[..at]);
            let mut bad = made.clone();
            bad[at] ^= 0xff;
            if let Ok(found) = entries(&bad) {
                for entry in found {
                    let _ = entry.unpack();
                }
            }
        }
    }
}
