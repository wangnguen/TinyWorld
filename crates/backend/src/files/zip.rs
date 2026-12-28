//! Zips that Explorer opens: names in UTF-8, deflated unless the content is packed already, and the 64-bit fields for files
//! and archives beyond 4 GB.

use super::output::{Output, beside, stem};
use super::{Outcome, Reason, Saved, Trouble, extension};
use flate2::write::DeflateEncoder;
use flate2::{Compression, Crc};
use std::collections::HashSet;
use std::fs::{self, File};
use std::io::{self, BufWriter, Read, Seek, SeekFrom, Write};
use std::path::{Path, PathBuf};
use std::time::SystemTime;

const LOCAL: u32 = 0x0403_4b50;
const CENTRAL: u32 = 0x0201_4b50;
const END: u32 = 0x0605_4b50;
const END_64: u32 = 0x0606_4b50;
const LOCATOR_64: u32 = 0x0706_4b50;
const UTF8: u16 = 1 << 11;
const STORED: u16 = 0;
const DEFLATED: u16 = 8;
/// Offset of the CRC in a local header; the two sizes follow it.
const CRC_AT: u64 = 14;
/// Files from here on get 64-bit sizes. Deflating what cannot be packed makes it a little larger, hence the distance.
const LARGE: u64 = u32::MAX as u64 - (64 << 20);
/// Deflating these again takes time and saves nothing.
const PACKED: [&str; 28] = [
    "jpg", "jpeg", "png", "webp", "heic", "avif", "gif", "mp4", "mov", "m4v", "mkv", "webm", "avi", "wmv", "mp3",
    "m4a", "aac", "ogg", "opus", "flac", "zip", "7z", "rar", "gz", "docx", "xlsx", "pptx", "apk",
];

pub(super) struct Entry {
    /// Ends with a slash when it is an empty folder.
    pub name: String,
    pub path: PathBuf,
    pub bytes: u64,
    pub folder: bool,
}

/// `path` and everything below it, named from `name` on. Links to other places are followed when the user chose them, but
/// left out below that: they could go in circles.
fn collect(path: &Path, name: String, into: &mut Vec<Entry>) -> Outcome<()> {
    collect_as(fs::metadata(path), path, name, into)
}

fn collect_as(meta: io::Result<fs::Metadata>, path: &Path, name: String, into: &mut Vec<Entry>) -> Outcome<()> {
    let meta = meta.map_err(Trouble::read(path))?;
    if meta.is_symlink() {
        return Ok(());
    }
    if !meta.is_dir() {
        into.push(Entry {
            name,
            path: path.to_owned(),
            bytes: meta.len(),
            folder: false,
        });
        return Ok(());
    }
    let mut inside: Vec<PathBuf> = fs::read_dir(path)
        .and_then(|dir| dir.map(|entry| entry.map(|e| e.path())).collect())
        .map_err(Trouble::read(path))?;
    inside.sort();
    if inside.is_empty() {
        into.push(Entry {
            name: name + "/",
            path: path.to_owned(),
            bytes: 0,
            folder: true,
        });
        return Ok(());
    }
    for path in inside {
        let file = path.file_name().unwrap_or_default().to_string_lossy().into_owned();
        collect_as(fs::symlink_metadata(&path), &path, format!("{name}/{file}"), into)?;
    }
    Ok(())
}

/// Files below `paths` and their size, without reading them.
pub(super) fn measure(paths: &[PathBuf]) -> (usize, u64) {
    let mut entries = Vec::new();
    for path in paths {
        let _ = collect(path, String::new(), &mut entries);
    }
    entries.retain(|entry| !entry.folder);
    (entries.len(), entries.iter().map(|entry| entry.bytes).sum())
}

pub(super) fn pack(paths: &[PathBuf], done: &mut dyn FnMut(f32)) -> Outcome<Saved> {
    let first = paths.first().ok_or(Reason::Read)?;
    pack_as(paths, beside(first), &stem(first), done)
}

/// Everything in `paths`, with the names it gets in an archive.
pub(super) fn gather(paths: &[PathBuf]) -> Outcome<Vec<Entry>> {
    let mut entries = Vec::new();
    let mut taken = HashSet::new();
    for path in paths {
        // A whole drive has no name: "E:" becomes "E".
        let name = path.file_name().map_or_else(
            || path.to_string_lossy().trim_end_matches([':', '\\']).to_owned(),
            |name| name.to_string_lossy().into_owned(),
        );
        collect(path, free(&mut taken, name), &mut entries)?;
    }
    Ok(entries)
}

/// Packs `paths` into `dir/name.zip`.
pub(super) fn pack_as(paths: &[PathBuf], dir: &Path, name: &str, done: &mut dyn FnMut(f32)) -> Outcome<Saved> {
    let entries = gather(paths)?;
    let total: u64 = entries.iter().map(|entry| entry.bytes).sum();
    let out = Output::new(dir, name, "zip");
    let mut writer = Writer::new(BufWriter::with_capacity(1 << 20, File::create(&out.path)?));
    let mut read = 0;
    for entry in &entries {
        writer.add(entry, &mut |bytes| {
            read += bytes;
            done(read as f32 / total.max(1) as f32);
        })?;
    }
    writer.finish()?;
    let after = out.bytes();
    Ok(Saved {
        path: out.keep()?,
        count: entries.iter().filter(|entry| !entry.folder).count(),
        before: total,
        after,
    })
}

/// `name`, with a number when files of the same name come from different folders.
fn free(taken: &mut HashSet<String>, name: String) -> String {
    let (stem, dot, ext) = match name.rfind('.') {
        Some(at) if at > 0 => (name[..at].to_owned(), ".", name[at + 1..].to_owned()),
        _ => (name.clone(), "", String::new()),
    };
    let mut free = name;
    let mut number = 2;
    while !taken.insert(free.to_lowercase()) {
        free = format!("{stem} ({number}){dot}{ext}");
        number += 1;
    }
    free
}

/// Date and time of a zip: local time, in steps of two seconds, from 1980 on.
fn dos_time(time: SystemTime) -> (u16, u16) {
    let zoned = jiff::Timestamp::try_from(time)
        .unwrap_or_default()
        .to_zoned(jiff::tz::TimeZone::system());
    let year = zoned.year() - 1980;
    if !(0..128).contains(&year) {
        return (0, (1 << 5) | 1);
    }
    let clock = (zoned.hour() as u16) << 11 | (zoned.minute() as u16) << 5 | ((zoned.second() as u16) / 2);
    let date = (year as u16) << 9 | (zoned.month() as u16) << 5 | zoned.day() as u16;
    (clock, date)
}

struct Writer<W: Write + Seek> {
    out: W,
    at: u64,
    central: Vec<u8>,
    count: u64,
}

/// Counts what goes through.
struct Counted<'a, W: Write>(&'a mut W, u64);

impl<W: Write> Write for Counted<'_, W> {
    fn write(&mut self, bytes: &[u8]) -> io::Result<usize> {
        let written = self.0.write(bytes)?;
        self.1 += written as u64;
        Ok(written)
    }

    fn flush(&mut self) -> io::Result<()> {
        self.0.flush()
    }
}

fn short(into: &mut Vec<u8>, values: &[u16]) {
    values.iter().for_each(|v| into.extend_from_slice(&v.to_le_bytes()));
}

fn long(into: &mut Vec<u8>, values: &[u32]) {
    values.iter().for_each(|v| into.extend_from_slice(&v.to_le_bytes()));
}

fn huge(into: &mut Vec<u8>, values: &[u64]) {
    values.iter().for_each(|v| into.extend_from_slice(&v.to_le_bytes()));
}

fn fits(value: u64) -> u32 {
    u32::try_from(value).unwrap_or(u32::MAX)
}

impl<W: Write + Seek> Writer<W> {
    fn new(out: W) -> Self {
        Self {
            out,
            at: 0,
            central: Vec::new(),
            count: 0,
        }
    }

    fn add(&mut self, entry: &Entry, read: &mut dyn FnMut(u64)) -> Outcome<()> {
        let name_len = u16::try_from(entry.name.len()).map_err(|_| Trouble::new(Reason::Read, "long name"))?;
        let large = entry.bytes >= LARGE;
        let method = if entry.folder || PACKED.contains(&extension(&entry.path).as_str()) {
            STORED
        } else {
            DEFLATED
        };
        let modified = fs::metadata(&entry.path)
            .and_then(|m| m.modified())
            .unwrap_or(SystemTime::UNIX_EPOCH);
        let (clock, date) = dos_time(modified);
        let version = if large { 45 } else { 20 };
        let start = self.at;

        // The CRC and the sizes are filled in once they are known.
        let mut head = Vec::with_capacity(50);
        long(&mut head, &[LOCAL]);
        short(&mut head, &[version, UTF8, method, clock, date]);
        long(&mut head, &[0, 0, 0]);
        short(&mut head, &[name_len, if large { 20 } else { 0 }]);
        head.extend_from_slice(entry.name.as_bytes());
        if large {
            short(&mut head, &[1, 16]);
            huge(&mut head, &[0, 0]);
        }
        self.out.write_all(&head)?;

        let (mut crc, mut packed, mut size) = (0, 0, 0);
        if !entry.folder {
            (crc, packed, size) = self.copy(&entry.path, method, read)?;
        }
        if !large && (size > u64::from(u32::MAX) || packed > u64::from(u32::MAX)) {
            return Err(Trouble::new(Reason::Read, "the file grew while it was read"));
        }
        self.at = start + head.len() as u64 + packed;
        let mut known = Vec::with_capacity(12);
        let sizes = if large {
            [u32::MAX; 2]
        } else {
            [fits(packed), fits(size)]
        };
        long(&mut known, &[crc, sizes[0], sizes[1]]);
        self.out.seek(SeekFrom::Start(start + CRC_AT))?;
        self.out.write_all(&known)?;
        if large {
            let mut real = Vec::with_capacity(16);
            huge(&mut real, &[size, packed]);
            self.out.seek(SeekFrom::Start(start + 30 + u64::from(name_len) + 4))?;
            self.out.write_all(&real)?;
        }
        self.out.seek(SeekFrom::Start(self.at))?;

        let mut extra = Vec::new();
        if large {
            huge(&mut extra, &[size, packed]);
        }
        if start >= u64::from(u32::MAX) {
            huge(&mut extra, &[start]);
        }
        let central = &mut self.central;
        long(central, &[CENTRAL]);
        short(
            central,
            &[
                45,
                if extra.is_empty() { version } else { 45 },
                UTF8,
                method,
                clock,
                date,
            ],
        );
        central.extend_from_slice(&known);
        let extra_len = if extra.is_empty() { 0 } else { extra.len() as u16 + 4 };
        short(central, &[name_len, extra_len, 0, 0, 0]);
        // The attribute of a folder.
        long(central, &[if entry.folder { 0x10 } else { 0 }, fits(start)]);
        central.extend_from_slice(entry.name.as_bytes());
        if !extra.is_empty() {
            short(central, &[1, extra.len() as u16]);
            central.extend_from_slice(&extra);
        }
        self.count += 1;
        Ok(())
    }

    /// Copies the file into the zip. CRC, size in the zip, size.
    fn copy(&mut self, path: &Path, method: u16, read: &mut dyn FnMut(u64)) -> Outcome<(u32, u64, u64)> {
        let mut file = File::open(path).map_err(Trouble::read(path))?;
        let mut crc = Crc::new();
        let mut buffer = vec![0; 256 << 10];
        let mut out = Counted(&mut self.out, 0);
        let mut deflate = (method == DEFLATED).then(|| DeflateEncoder::new(Vec::new(), Compression::default()));
        loop {
            let count = file.read(&mut buffer).map_err(Trouble::read(path))?;
            if count == 0 {
                break;
            }
            crc.update(&buffer[..count]);
            match &mut deflate {
                Some(deflate) => {
                    deflate.write_all(&buffer[..count])?;
                    out.write_all(deflate.get_ref())?;
                    deflate.get_mut().clear();
                }
                None => out.write_all(&buffer[..count])?,
            }
            read(count as u64);
        }
        if let Some(deflate) = deflate {
            out.write_all(&deflate.finish()?)?;
        }
        // The size of the file as it was read; `Crc` counts only 32 bits of it.
        let packed = out.1;
        let size = file.stream_position().map_err(Trouble::read(path))?;
        Ok((crc.sum(), packed, size))
    }

    fn finish(mut self) -> io::Result<()> {
        let size = self.central.len() as u64;
        let mut end = Vec::with_capacity(98);
        if self.count >= u64::from(u16::MAX) || self.at >= u64::from(u32::MAX) || size >= u64::from(u32::MAX) {
            long(&mut end, &[END_64]);
            huge(&mut end, &[44]);
            short(&mut end, &[45, 45]);
            long(&mut end, &[0, 0]);
            huge(&mut end, &[self.count, self.count, size, self.at]);
            long(&mut end, &[LOCATOR_64, 0]);
            huge(&mut end, &[self.at + size]);
            long(&mut end, &[1]);
        }
        let count = u16::try_from(self.count).unwrap_or(u16::MAX);
        long(&mut end, &[END]);
        short(&mut end, &[0, 0, count, count]);
        long(&mut end, &[fits(size), fits(self.at)]);
        short(&mut end, &[0]);
        self.out.write_all(&self.central)?;
        self.out.write_all(&end)?;
        self.out.flush()
    }
}

#[cfg(test)]
mod tests {
    use super::super::output::tests::Folder;
    use super::*;

    fn run(command: &mut std::process::Command) {
        let run = command.output().unwrap();
        assert!(run.status.success(), "{}", String::from_utf8_lossy(&run.stderr));
    }

    #[test]
    fn a_folder_is_packed_whole_and_windows_reads_it() {
        let folder = Folder::new("zip");
        folder.write("Ảnh/một.txt", &b"abc ".repeat(20_000));
        folder.write("Ảnh/sâu/hai.jpg", b"not really a picture");
        fs::create_dir_all(folder.0.join("Ảnh/trống")).unwrap();
        let mut last = 0.0;
        let saved = pack(&[folder.0.join("Ảnh")], &mut |done| last = done).unwrap();
        assert_eq!((saved.count, last), (2, 1.0));
        assert_eq!(saved.path.file_name().unwrap(), "Ảnh.zip");
        assert!(saved.after < saved.before / 10, "{} of {}", saved.after, saved.before);
        // Not the tar of Windows: it knows only the letters of the language Windows is set to.
        let out = folder.0.join("out");
        run(std::process::Command::new("powershell")
            .args(["-NoProfile", "-Command"])
            .arg(
                "$ErrorActionPreference = 'Stop'; Add-Type -AssemblyName System.IO.Compression.FileSystem; \
                 [IO.Compression.ZipFile]::ExtractToDirectory($env:PACKED, $env:UNPACKED)",
            )
            .env("PACKED", &saved.path)
            .env("UNPACKED", &out));
        assert_eq!(fs::read(out.join("Ảnh/một.txt")).unwrap(), b"abc ".repeat(20_000));
        assert_eq!(fs::read(out.join("Ảnh/sâu/hai.jpg")).unwrap(), b"not really a picture");
        assert!(out.join("Ảnh/trống").is_dir());
    }

    #[test]
    fn tar_finds_no_mistake_in_a_zip() {
        let folder = Folder::new("tar");
        folder.write("d/long.txt", &b"abc ".repeat(20_000));
        folder.write("d/e/short.jpg", b"not really a picture");
        let saved = pack(&[folder.0.join("d")], &mut |_| {}).unwrap();
        let out = folder.0.join("out");
        fs::create_dir_all(&out).unwrap();
        // It checks the CRC of everything it unpacks.
        let tar = std::env::var("WINDIR").unwrap() + "\\System32\\tar.exe";
        run(std::process::Command::new(tar)
            .arg("-xf")
            .arg(&saved.path)
            .arg("-C")
            .arg(&out));
        assert_eq!(fs::read(out.join("d/long.txt")).unwrap(), b"abc ".repeat(20_000));
        assert_eq!(fs::read(out.join("d/e/short.jpg")).unwrap(), b"not really a picture");
    }

    #[test]
    fn files_of_the_same_name_from_two_folders_both_go_in() {
        let mut taken = HashSet::new();
        let mut name = |name: &str| free(&mut taken, name.into());
        assert_eq!(name("a.txt"), "a.txt");
        assert_eq!(name("A.TXT"), "A (2).TXT");
        assert_eq!(name("a.txt"), "a (3).txt");
        assert_eq!(name(".env"), ".env");
        assert_eq!(name(".env"), ".env (2)");
    }

    #[test]
    fn a_folder_is_measured_with_everything_in_it() {
        let folder = Folder::new("measure");
        folder.write("d/a.bin", &[0; 10]);
        folder.write("d/b.bin", &[0; 5]);
        assert_eq!(measure(&[folder.0.join("d")]), (2, 15));
    }
}
