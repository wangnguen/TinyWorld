//! Reads zips: the list at the end of the file says what is in it and where.

use super::lock::Lock;
use super::unpack::{Item, Target, wrong};
use super::{Outcome, Reason, Secret, Trouble};
use flate2::Crc;
use flate2::read::DeflateDecoder;
use std::fs::File;
use std::io::{BufReader, Read, Seek, SeekFrom};
use std::path::{Path, PathBuf};
use std::time::SystemTime;
use windows_sys::Win32::Globalization::{CP_OEMCP, MultiByteToWideChar};

const LOCAL: &[u8] = b"PK\x03\x04";
const CENTRAL: &[u8] = b"PK\x01\x02";
const END: &[u8] = b"PK\x05\x06";
const END_64: &[u8] = b"PK\x06\x06";
const LOCATOR_64: &[u8] = b"PK\x06\x07";
const END_BYTES: usize = 22;
const LOCATOR_BYTES: usize = 20;
/// The end can have a comment this long after it.
const COMMENT: usize = u16::MAX as usize;
/// The list of a zip with a million files is smaller than this.
const LIST_MOST: u64 = 256 << 20;

const LOCKED: u16 = 1;
/// The sums only come after each file.
const LATE: u16 = 1 << 3;
/// A lock that only the program knows which made it.
const STRONG: u16 = 1 << 6;
const UTF8: u16 = 1 << 11;
const STORED: u16 = 0;
const DEFLATED: u16 = 8;
/// Stands for AES; the real way is in an extra field.
const SEALED: u16 = 99;
/// Extra fields: sizes with 64 bits, and the name in UTF-8.
const EXTRA_64: u16 = 1;
const EXTRA_NAME: u16 = 0x7075;
const EXTRA_AES: u16 = 0x9901;
const FOLDER: u32 = 0x10;

struct Entry {
    item: Item,
    method: u16,
    crc: u32,
    packed: u64,
    /// Where its own header is.
    at: u64,
    modified: Option<SystemTime>,
    lock: Option<Lock>,
}

pub(super) fn is_locked(path: &Path) -> bool {
    let entries = File::open(path).ok().and_then(|mut file| list(&mut file, path).ok());
    entries.is_some_and(|entries| entries.iter().any(|entry| entry.lock.is_some()))
}

pub(super) fn unpack(path: &Path, secret: Option<&Secret>, done: &mut dyn FnMut(f32)) -> Outcome<(PathBuf, u64)> {
    let mut file = File::open(path).map_err(Trouble::read(path))?;
    let entries = list(&mut file, path)?;
    if secret.is_none() && entries.iter().any(|entry| entry.lock.is_some()) {
        return Err(Reason::Locked.into());
    }
    let items: Vec<Item> = entries.iter().map(|entry| entry.item.clone()).collect();
    let mut target = Target::new(path, &items)?;
    for (index, entry) in entries.iter().enumerate() {
        if entry.item.folder {
            target.folder(index)?;
            continue;
        }
        if !target.wants(index) {
            continue;
        }
        let name = &entry.item.name;
        let mut head = [0; 30];
        file.seek(SeekFrom::Start(entry.at)).map_err(Trouble::read(path))?;
        file.read_exact(&mut head).map_err(Trouble::read(path))?;
        if !head.starts_with(LOCAL) {
            return Err(wrong(name, "is not where the list says"));
        }
        let skip = i64::from(short(&head, 26)) + i64::from(short(&head, 28));
        file.seek(SeekFrom::Current(skip)).map_err(Trouble::read(path))?;
        let packed = BufReader::with_capacity(256 << 10, (&mut file).take(entry.packed));
        let packed: Box<dyn Read> = match (entry.lock, secret) {
            (Some(lock), Some(secret)) => lock.open(packed, entry.packed, secret)?,
            _ => Box::new(packed),
        };
        let mut from = Summed {
            from: if entry.method == DEFLATED {
                Box::new(DeflateDecoder::new(packed))
            } else {
                packed
            },
            crc: Crc::new(),
        };
        let mut made = target.file(index, &entry.item, entry.modified, &mut from, done);
        let sums = !matches!(entry.lock, Some(Lock::Aes { sums: false, .. }));
        if made.is_ok() && sums && from.crc.sum() != entry.crc {
            made = Err(wrong(name, "is damaged"));
        }
        made.map_err(|e| match entry.lock {
            // One in 256 wrong passwords only shows here.
            Some(Lock::Old { .. }) if e.reason == Reason::Read => Trouble::new(Reason::Locked, e.detail),
            _ => e,
        })?;
    }
    target.keep()
}

/// Adds up what goes through.
struct Summed<'a> {
    from: Box<dyn Read + 'a>,
    crc: Crc,
}

impl Read for Summed<'_> {
    fn read(&mut self, buffer: &mut [u8]) -> std::io::Result<usize> {
        let count = self.from.read(buffer)?;
        self.crc.update(&buffer[..count]);
        Ok(count)
    }
}

fn short(bytes: &[u8], at: usize) -> u16 {
    bytes.get(at..at + 2).map_or(0, |b| u16::from_le_bytes([b[0], b[1]]))
}

fn long(bytes: &[u8], at: usize) -> u32 {
    (bytes.get(at..at + 4)).map_or(0, |b| u32::from_le_bytes([b[0], b[1], b[2], b[3]]))
}

fn huge(bytes: &[u8], at: usize) -> u64 {
    u64::from(long(bytes, at)) | u64::from(long(bytes, at + 4)) << 32
}

/// Everything in the zip. One that is packed in a way unknown here is refused as a whole.
fn list(file: &mut File, path: &Path) -> Outcome<Vec<Entry>> {
    let read = Trouble::read(path);
    let length = file.metadata().map_err(&read)?.len();
    let tail_at = length.saturating_sub((END_BYTES + COMMENT + LOCATOR_BYTES) as u64);
    let mut tail = Vec::new();
    file.seek(SeekFrom::Start(tail_at)).map_err(&read)?;
    file.read_to_end(&mut tail).map_err(&read)?;
    let Some(end_at) = end(&tail) else {
        let mut start = [0; 4];
        file.rewind().map_err(&read)?;
        let is_zip = file.read_exact(&mut start).is_ok() && start == LOCAL;
        // The end of a download that broke off is missing.
        let reason = if is_zip { Reason::Half } else { Reason::Read };
        return Err(Trouble::new(reason, format!("{}: no list", path.display())));
    };
    let end = &tail[end_at..];
    if short(end, 4) != 0 || short(end, 6) != 0 {
        // Split into several files, which are not there.
        return Err(Trouble::new(
            Reason::Half,
            format!("{}: one of several", path.display()),
        ));
    }
    let (mut count, mut size, mut at) = (
        u64::from(short(end, 10)),
        u64::from(long(end, 12)),
        u64::from(long(end, 16)),
    );
    let mut list_end = tail_at + end_at as u64;
    let locator = end_at.checked_sub(LOCATOR_BYTES).map(|at| &tail[at..end_at]);
    if let Some(locator) = locator.filter(|locator| locator.starts_with(LOCATOR_64)) {
        let mut large = [0; 56];
        file.seek(SeekFrom::Start(huge(locator, 8))).map_err(&read)?;
        file.read_exact(&mut large).map_err(&read)?;
        if large.starts_with(END_64) {
            (count, size, at) = (huge(&large, 32), huge(&large, 40), huge(&large, 48));
            list_end = huge(locator, 8);
        }
    }
    // Something may stand before the zip, such as the program of one that unpacks itself. All places count from there on.
    let start = (at.checked_add(size)).and_then(|end| list_end.checked_sub(end));
    let start = start.ok_or_else(|| Trouble::new(Reason::Half, format!("{}: cut off", path.display())))?;
    if size > LIST_MOST {
        return Err(wrong(&path.to_string_lossy(), "its list is too long"));
    }
    let mut bytes = vec![0; size as usize];
    file.seek(SeekFrom::Start(start + at)).map_err(&read)?;
    file.read_exact(&mut bytes).map_err(&read)?;

    let mut entries = Vec::new();
    let mut rest = &bytes[..];
    for _ in 0..count {
        let (entry, more) = entry(rest, start).ok_or_else(|| wrong(&path.to_string_lossy(), "its list is damaged"))?;
        let (flags, name) = (short(rest, 8), &entry.item.name);
        if flags & STRONG != 0 {
            return Err(Trouble::new(Reason::Method, format!("{name}: strong lock")));
        }
        if !entry.item.folder && !matches!(entry.method, STORED | DEFLATED) {
            return Err(Trouble::new(Reason::Method, format!("{name}: method {}", entry.method)));
        }
        entries.push(entry);
        rest = more;
    }
    Ok(entries)
}

/// Where the end begins: the last one whose comment goes just up to the end of the file, or else the last one.
fn end(tail: &[u8]) -> Option<usize> {
    let ends = || {
        let last = tail.len().checked_sub(END_BYTES);
        (0..last.map_or(0, |last| last + 1))
            .rev()
            .filter(|&at| tail[at..].starts_with(END))
    };
    let whole = ends().find(|&at| at + END_BYTES + usize::from(short(tail, at + 20)) == tail.len());
    whole.or_else(|| ends().next())
}

/// The first entry of the list, and what comes after it.
fn entry(bytes: &[u8], start: u64) -> Option<(Entry, &[u8])> {
    const HEAD: usize = 46;
    if !bytes.starts_with(CENTRAL) || bytes.len() < HEAD {
        return None;
    }
    let (name_len, extra_len) = (usize::from(short(bytes, 28)), usize::from(short(bytes, 30)));
    let name = bytes.get(HEAD..HEAD + name_len)?;
    let extra = bytes.get(HEAD + name_len..HEAD + name_len + extra_len)?;
    let rest = bytes.get(HEAD + name_len + extra_len + usize::from(short(bytes, 32))..)?;
    let (mut packed, mut size, mut at) = (
        u64::from(long(bytes, 20)),
        u64::from(long(bytes, 24)),
        u64::from(long(bytes, 42)),
    );
    if let Some(large) = field(extra, EXTRA_64) {
        // Only those that did not fit are there, in this order.
        let mut next = 0;
        for value in [&mut size, &mut packed, &mut at] {
            if *value == u64::from(u32::MAX) && large.len() >= next + 8 {
                *value = huge(large, next);
                next += 8;
            }
        }
    }
    let name = title(name, short(bytes, 8), extra);
    // The upper half of the version is the system it was made on; only that of DOS and Windows has this mark.
    let marked = bytes[5] == 0 && long(bytes, 38) & FOLDER != 0;
    let folder = name.ends_with(['/', '\\']) || marked && size == 0;
    let (flags, mut method, crc) = (short(bytes, 8), short(bytes, 10), long(bytes, 16));
    let clock = short(bytes, 12);
    let mut lock = None;
    if flags & LOCKED != 0 && !folder {
        let aes = field(extra, EXTRA_AES).filter(|field| method == SEALED && field.len() >= 7);
        lock = Some(match aes {
            Some(field) if (1..=3).contains(&field[4]) => {
                method = short(field, 5);
                Lock::Aes {
                    strength: field[4],
                    sums: short(field, 0) == 1,
                }
            }
            _ => {
                let check = if flags & LATE != 0 {
                    clock >> 8
                } else {
                    (crc >> 24) as u16
                };
                Lock::Old { check: check as u8 }
            }
        });
    }
    let entry = Entry {
        item: Item {
            name,
            folder,
            bytes: if folder { 0 } else { size },
        },
        method,
        crc,
        packed,
        at: start.checked_add(at)?,
        modified: time(clock, short(bytes, 14)),
        lock,
    };
    Some((entry, rest))
}

/// What an extra field holds.
fn field(mut extra: &[u8], id: u16) -> Option<&[u8]> {
    while extra.len() >= 4 {
        let length = usize::from(short(extra, 2));
        let inside = extra.get(4..4 + length)?;
        if short(extra, 0) == id {
            return Some(inside);
        }
        extra = &extra[4 + length..];
    }
    None
}

/// The name of a file. Old programs write it in the letters Windows is set to, without a word about it.
fn title(name: &[u8], flags: u16, extra: &[u8]) -> String {
    if let Ok(name) = std::str::from_utf8(name) {
        return name.to_owned();
    }
    if flags & UTF8 != 0 {
        return String::from_utf8_lossy(name).into_owned();
    }
    let mut crc = Crc::new();
    crc.update(name);
    // It only counts as long as it belongs to this very name.
    let better = field(extra, EXTRA_NAME).filter(|field| field.len() > 5 && long(field, 1) == crc.sum());
    if let Some(better) = better.and_then(|field| std::str::from_utf8(&field[5..]).ok()) {
        return better.to_owned();
    }
    old_letters(name)
}

fn old_letters(name: &[u8]) -> String {
    // A letter never needs more than one place for each of its bytes.
    let mut wide = vec![0u16; name.len()];
    let length = name.len() as i32;
    // SAFETY: both lengths are those of the slices, and a name has at most 65535 bytes.
    let count = unsafe { MultiByteToWideChar(CP_OEMCP, 0, name.as_ptr(), length, wide.as_mut_ptr(), length) };
    if count <= 0 {
        return String::from_utf8_lossy(name).into_owned();
    }
    String::from_utf16_lossy(&wide[..count as usize])
}

/// The opposite of `zip::dos_time`.
fn time(clock: u16, date: u16) -> Option<SystemTime> {
    let part = |value: u16, from: u16, bits: u16| ((value >> from) & ((1 << bits) - 1)) as i8;
    let year = 1980 + (date >> 9) as i16;
    let day = jiff::civil::Date::new(year, part(date, 5, 4), part(date, 0, 5)).ok()?;
    let time = jiff::civil::Time::new(part(clock, 11, 5), part(clock, 5, 6), part(clock, 0, 5) * 2, 0).ok()?;
    let zoned = day.to_datetime(time).to_zoned(jiff::tz::TimeZone::system()).ok()?;
    Some(zoned.timestamp().into())
}

#[cfg(test)]
mod tests {
    use super::super::output::tests::Folder;
    use super::super::zip;
    use super::*;
    use std::fs;
    use std::time::Duration;

    fn unpacked(path: &Path) -> Outcome<(PathBuf, u64)> {
        unpack(path, None, &mut |_| {})
    }

    fn reason(path: &Path) -> Reason {
        unpacked(path).unwrap_err().reason
    }

    #[test]
    fn what_was_packed_comes_out_again() {
        let folder = Folder::new("unzip");
        let one = folder.write("Ảnh/một.txt", &b"abc ".repeat(200_000));
        folder.write("Ảnh/sâu/hai.jpg", b"not really a picture");
        folder.write("Ảnh/rỗng.txt", b"");
        fs::create_dir_all(folder.0.join("Ảnh/trống")).unwrap();
        let zip = zip::pack(&[folder.0.join("Ảnh")], &mut |_| {}).unwrap().path;
        let mut last = 0.0;
        let (made, bytes) = unpack(&zip, None, &mut |done| last = done).unwrap();
        // The folder in it is enough, and the one that is there stays as it is.
        assert_eq!(made, folder.0.join("Ảnh (2)"));
        assert_eq!((bytes, last), (800_020, 1.0));
        assert_eq!(fs::read(made.join("một.txt")).unwrap(), b"abc ".repeat(200_000));
        assert_eq!(fs::read(made.join("sâu/hai.jpg")).unwrap(), b"not really a picture");
        assert_eq!(fs::read(made.join("rỗng.txt")).unwrap(), b"");
        assert!(made.join("trống").is_dir());
        let changed = |path: &Path| fs::metadata(path).unwrap().modified().unwrap();
        let apart = changed(&one)
            .duration_since(changed(&made.join("một.txt")))
            .unwrap_or_default();
        assert!(apart <= Duration::from_secs(2), "{apart:?}");
        assert_eq!(folder.names(), ["Ảnh", "Ảnh (2)", "Ảnh.zip"]);
    }

    #[test]
    fn loose_files_get_a_folder() {
        let folder = Folder::new("unzip-loose");
        let files = [folder.write("a.txt", b"a"), folder.write("b.txt", b"b")];
        let zip = zip::pack(&files, &mut |_| {}).unwrap().path;
        let zip_as = folder.0.join("Hai file. .zip");
        fs::rename(zip, &zip_as).unwrap();
        let (made, _) = unpacked(&zip_as).unwrap();
        assert_eq!(made, folder.0.join("Hai file_"));
        assert_eq!(fs::read(made.join("b.txt")).unwrap(), b"b");
    }

    #[test]
    fn a_zip_of_windows_is_read() {
        let folder = Folder::new("unzip-windows");
        folder.write("d/Bánh mì.txt", &b"abc ".repeat(20_000));
        let zip = folder.0.join("w.zip");
        let run = std::process::Command::new("powershell")
            .args(["-NoProfile", "-Command"])
            .arg("$ErrorActionPreference = 'Stop'; Compress-Archive -Path $env:FROM -DestinationPath $env:TO")
            .env("FROM", folder.0.join("d"))
            .env("TO", &zip)
            .output()
            .unwrap();
        assert!(run.status.success(), "{}", String::from_utf8_lossy(&run.stderr));
        fs::rename(folder.0.join("d"), folder.0.join("was")).unwrap();
        let (made, _) = unpacked(&zip).unwrap();
        assert_eq!(made, folder.0.join("d"));
        assert_eq!(fs::read(made.join("Bánh mì.txt")).unwrap(), b"abc ".repeat(20_000));
    }

    #[test]
    fn a_zip_that_is_not_whole_or_not_right_leaves_nothing() {
        let folder = Folder::new("unzip-broken");
        let text: Vec<u8> = (0..60_000u32).flat_map(|n| (n * n).to_le_bytes()).collect();
        let file = folder.write("a.txt", &text);
        let zip = zip::pack(&[file], &mut |_| {}).unwrap().path;
        let whole = fs::read(&zip).unwrap();
        let list_at = whole.windows(4).rposition(|four| four == CENTRAL).unwrap();
        let with = |change: &dyn Fn(&mut Vec<u8>)| {
            let mut bytes = whole.clone();
            change(&mut bytes);
            reason(&folder.write("b.zip", &bytes))
        };
        assert_eq!(with(&|bytes| bytes.truncate(whole.len() / 2)), Reason::Half);
        assert_eq!(with(&|bytes| bytes.truncate(whole.len() - 1)), Reason::Half);
        assert_eq!(
            with(&|bytes| *bytes = b"just some words, no zip at all".to_vec()),
            Reason::Read
        );
        assert_eq!(with(&|bytes| bytes.clear()), Reason::Read);
        assert_eq!(with(&|bytes| bytes[5000] ^= 0xff), Reason::Read, "damaged");
        assert_eq!(with(&|bytes| bytes[list_at + 8] |= 1), Reason::Locked);
        assert_eq!(with(&|bytes| bytes[list_at + 10] = 14), Reason::Method);
        // The list tells a smaller size than the file has.
        assert_eq!(with(&|bytes| bytes[list_at + 26] = 0), Reason::Read);
        assert_eq!(folder.names(), ["a.txt", "a.zip", "b.zip"]);
    }

    #[test]
    fn a_zip_with_a_password_only_opens_with_that() {
        use base64::Engine;
        /// Made by 7-Zip with the password "abc": the old way, and AES with 128 and 256 bits.
        const LOCKED: [&str; 3] = [
            "UEsDBBQAAQAAAPZxnF1Et7UlJwAAABsAAAAFAAAAYS50eHTZxrtvvqm6v1SzvX2Ne7L0ZKSSVKNxlj8KXkxLCyFXMJSN+hDOVPRQSwECPwAUAAEAAAD2cZxdRLe1JScAAAAbAAAABQAkAAAAAAAAACAAAAAAAAAAYS50eHQKACAAAAAAAAEAGAB0h9k/m5bdAXSH2T+blt0BYGDZP5uW3QFQSwUGAAAAAAEAAQBXAAAASgAAAAAA",
            "UEsDBDMAAQBjAPZxnF0AAAAALwAAABsAAAAFAAsAYS50eHQBmQcAAgBBRQEAAP53FgxZLWFBPSBQVAxZX1q215Q5v2JVDcbbW/eVZAjAF6JS6NhfFHcnNJmLyQULUEsBAj8AMwABAGMA9nGcXQAAAAAvAAAAGwAAAAUALwAAAAAAAAAgAAAAAAAAAGEudHh0CgAgAAAAAAABABgAdIfZP5uW3QF0h9k/m5bdAWBg2T+blt0BAZkHAAIAQUUBAABQSwUGAAAAAAEAAQBiAAAAXQAAAAAA",
            "UEsDBDMAAQBjAPZxnF0AAAAANwAAABsAAAAFAAsAYS50eHQBmQcAAgBBRQMAAH2fzIGmZureR0E/cpqvTWaGsihdsBn/hnz4PLg/QMVEvohImKNoKBriG9Duy+78FcCgKqDaWoxQSwECPwAzAAEAYwD2cZxdAAAAADcAAAAbAAAABQAvAAAAAAAAACAAAAAAAAAAYS50eHQKACAAAAAAAAEAGAB0h9k/m5bdAXSH2T+blt0BYGDZP5uW3QEBmQcAAgBBRQMAAFBLBQYAAAAAAQABAGIAAABlAAAAAAA=",
        ];
        let folder = Folder::new("unzip-locked");
        for zip in LOCKED {
            let bytes = base64::engine::general_purpose::STANDARD.decode(zip).unwrap();
            let path = folder.write("a.zip", &bytes);
            assert!(is_locked(&path));
            assert_eq!(reason(&path), Reason::Locked);
            let with = |secret: &str| unpack(&path, Secret::new(secret.into()).as_ref(), &mut |_| {});
            for wrong in ["abd", "ABC", "mật khẩu"] {
                assert_eq!(with(wrong).unwrap_err().reason, Reason::Locked, "{wrong}");
            }
            assert_eq!(folder.names(), ["a.zip"]);
            let (made, _) = with("abc").unwrap();
            assert_eq!(fs::read(made.join("a.txt")).unwrap(), b"xin chao xin chao xin chao\n");
            fs::remove_dir_all(made).unwrap();

            // One letter of the file is another: behind the name, the salt and the check of the largest lock.
            let mut damaged = bytes.clone();
            damaged[75] ^= 1;
            folder.write("a.zip", &damaged);
            assert!(with("abc").is_err());
            assert_eq!(folder.names(), ["a.zip"]);
        }
    }

    #[test]
    fn what_stands_before_or_after_a_zip_does_no_harm() {
        let folder = Folder::new("unzip-around");
        let file = folder.write("a.txt", b"abc");
        let zip = fs::read(zip::pack(&[file], &mut |_| {}).unwrap().path).unwrap();
        for (name, bytes) in [
            ("before.zip", [&b"MZ a program"[..], &zip].concat()),
            ("after.zip", [&zip, &b"\r\n"[..]].concat()),
        ] {
            let (made, _) = unpacked(&folder.write(name, &bytes)).unwrap();
            assert_eq!(fs::read(made.join("a.txt")).unwrap(), b"abc", "{name}");
        }
    }

    #[test]
    fn names_are_read_in_the_letters_they_were_written_in() {
        assert_eq!(title("Bánh".as_bytes(), 0, &[]), "Bánh");
        assert_eq!(title(b"plain.txt", 0, &[]), "plain.txt");
        let old = b"B\x82nh";
        let mut crc = Crc::new();
        crc.update(old);
        let field = |crc: u32| {
            let mut field = vec![0x75, 0x70, 10, 0, 1];
            field.extend(crc.to_le_bytes());
            field.extend("Bánh".as_bytes());
            field
        };
        assert_eq!(title(old, 0, &field(crc.sum())), "Bánh");
        let name = title(old, 0, &field(1));
        assert!(
            name.starts_with('B') && name.ends_with("nh") && name.chars().count() == 4,
            "{name}"
        );
    }

    #[test]
    fn a_strange_time_is_left_out() {
        assert!(time(0, 0).is_none(), "month 0");
        assert!(time(u16::MAX, u16::MAX).is_none());
        assert!(time(0, (1 << 5) | 1).is_some());
    }
}
