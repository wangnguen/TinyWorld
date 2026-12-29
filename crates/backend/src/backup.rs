//! One-file backup of everything the user made: settings, notes and their pictures, imported pets, the fish book,
//! reminders, the playlist and screen time.
//!
//! The backup is a plain zip that Explorer can open. Entries are stored without compression: nearly all of the size is
//! pictures, which are compressed already, and it keeps a zip library out of the app. Logs, the weather cache and the
//! development connection stay out.
//!
//! Restoring replaces the data as a whole. The stores keep their data in memory while the app runs, so `stage` only
//! checks and unpacks the backup and the swap (`apply_pending`) happens at the next start, before anything is loaded. The
//! data that was there moves to `before-restore`.

use crate::error::{AppError, AppResult};
use crate::i18n;
use crate::user_pets::is_user_id;
use serde::{Deserialize, Serialize};
use std::fs::{self, File};
use std::io::{self, BufWriter, Read, Seek, SeekFrom, Write};
use std::path::{Path, PathBuf};

const FILES: [&str; 12] = [
    "settings.json",
    "world.json",
    "notes.json",
    "stickies.json",
    "vitals.json",
    "alarms.json",
    "playlist.json",
    "stats.json",
    "tackle.json",
    "focus.json",
    "said.json",
    "task-usage.json",
];
/// Second copy that `tackle.json` falls back to. It moves away with the old data, or it would bring the old coins back.
const TACKLE_COPY: &str = "tackle.restore.json";
const IMAGES: &str = "notes-images";
const PETS: &str = "pets";
const INFO: &str = "backup.json";
const APP: &str = "TinyWorld";
const FORMAT: u32 = 1;

/// Unpacked and checked, waiting for the next start.
const READY: &str = "restore.ready";
const UNPACKING: &str = "restore.tmp";
/// The old data is out of the way and the new data is moving in.
const MOVING: &str = "restore.moving";
const OLD_MOVING: &str = "before-restore.tmp";
/// Data from before the last restore.
pub const OLD: &str = "before-restore";

const MAX_ENTRIES: usize = 5000;
const MAX_FILE_BYTES: u64 = 64 << 20;
const MAX_TOTAL_BYTES: u64 = 1 << 30;

const LOCAL: u32 = 0x0403_4b50;
const CENTRAL: u32 = 0x0201_4b50;
const END: u32 = 0x0605_4b50;
const LOCAL_LEN: u64 = 30;
const CENTRAL_LEN: usize = 46;
const END_LEN: usize = 22;
/// Entry names are UTF-8.
const UTF8: u16 = 1 << 11;
/// 1 January 1980, the earliest date a zip can hold.
const DATE: u16 = (1 << 5) | 1;

/// What a backup says about itself, and what is in it. Matches `BackupInfo` in packages/core.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Info {
    app: String,
    format: u32,
    /// App version that made it.
    pub version: String,
    /// Unix time in milliseconds.
    pub created: i64,
    #[serde(default)]
    pub notes: usize,
    #[serde(default)]
    pub pets: usize,
}

fn bad() -> AppError {
    AppError::bad_request(i18n::t("errors.backupBad"))
}

fn crc32(bytes: &[u8]) -> u32 {
    const TABLE: [u32; 256] = {
        let mut table = [0u32; 256];
        let mut i = 0;
        while i < 256 {
            let mut value = i as u32;
            let mut bit = 0;
            while bit < 8 {
                value = if value & 1 == 1 {
                    0xedb8_8320 ^ (value >> 1)
                } else {
                    value >> 1
                };
                bit += 1;
            }
            table[i] = value;
            i += 1;
        }
        table
    };
    !bytes.iter().fold(!0, |crc, &byte| {
        TABLE[((crc ^ u32::from(byte)) & 0xff) as usize] ^ (crc >> 8)
    })
}

/// A file name without folders, streams or anything else Windows reads specially.
fn is_plain_name(name: &str) -> bool {
    !name.is_empty()
        && name.len() <= 128
        && !name.starts_with('.')
        && !name.ends_with('.')
        && name
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || matches!(c, '-' | '_' | '.'))
}

/// Whether `name` is a path this app writes into a backup. Everything else in a zip is ignored, so a crafted one cannot
/// write outside the data directory.
fn is_ours(name: &str) -> bool {
    let parts: Vec<&str> = name.split('/').collect();
    match parts[..] {
        [file] => FILES.contains(&file),
        [IMAGES, file] => is_plain_name(file),
        [PETS, pet, file] => is_user_id(pet) && is_plain_name(file),
        _ => false,
    }
}

/// Files to back up, as (name in the zip, path).
fn collect(data_dir: &Path) -> io::Result<Vec<(String, PathBuf)>> {
    let files_in = |dir: &Path| -> io::Result<Vec<(String, PathBuf)>> {
        let mut found = Vec::new();
        if dir.is_dir() {
            for entry in fs::read_dir(dir)? {
                let entry = entry?;
                found.push((entry.file_name().to_string_lossy().into_owned(), entry.path()));
            }
        }
        found.sort();
        Ok(found)
    };
    let mut names: Vec<(String, PathBuf)> = FILES.iter().map(|f| ((*f).to_owned(), data_dir.join(f))).collect();
    for (name, path) in files_in(&data_dir.join(IMAGES))? {
        names.push((format!("{IMAGES}/{name}"), path));
    }
    for (pet, dir) in files_in(&data_dir.join(PETS))? {
        for (name, path) in files_in(&dir)? {
            names.push((format!("{PETS}/{pet}/{name}"), path));
        }
    }
    names.retain(|(name, path)| is_ours(name) && path.is_file());
    Ok(names)
}

struct ZipWriter<W: Write> {
    out: W,
    at: u64,
    central: Vec<u8>,
    count: u16,
}

impl<W: Write> ZipWriter<W> {
    fn new(out: W) -> Self {
        Self {
            out,
            at: 0,
            central: Vec::new(),
            count: 0,
        }
    }

    fn add(&mut self, name: &str, bytes: &[u8]) -> io::Result<()> {
        let too_big = || io::Error::other("backup too large");
        let size = u32::try_from(bytes.len()).map_err(|_| too_big())?;
        let offset = u32::try_from(self.at).map_err(|_| too_big())?;
        let name_len = u16::try_from(name.len()).map_err(|_| too_big())?;
        self.count = self.count.checked_add(1).ok_or_else(too_big)?;
        // Shared by both headers: version, flags, method 0 (stored), time, date, CRC, sizes, name length, no extra field.
        let mut common = Vec::with_capacity(26);
        for value in [20, UTF8, 0, 0, DATE] {
            common.extend_from_slice(&u16::to_le_bytes(value));
        }
        for value in [crc32(bytes), size, size] {
            common.extend_from_slice(&value.to_le_bytes());
        }
        common.extend_from_slice(&name_len.to_le_bytes());
        common.extend_from_slice(&[0; 2]);

        self.out.write_all(&LOCAL.to_le_bytes())?;
        self.out.write_all(&common)?;
        self.out.write_all(name.as_bytes())?;
        self.out.write_all(bytes)?;
        self.at += LOCAL_LEN + u64::from(name_len) + u64::from(size);

        self.central.extend_from_slice(&CENTRAL.to_le_bytes());
        self.central.extend_from_slice(&20u16.to_le_bytes());
        self.central.extend_from_slice(&common);
        // No comment, disk 0, no attributes.
        self.central.extend_from_slice(&[0; 10]);
        self.central.extend_from_slice(&offset.to_le_bytes());
        self.central.extend_from_slice(name.as_bytes());
        Ok(())
    }

    fn finish(mut self) -> io::Result<W> {
        let too_big = || io::Error::other("backup too large");
        let offset = u32::try_from(self.at).map_err(|_| too_big())?;
        let size = u32::try_from(self.central.len()).map_err(|_| too_big())?;
        self.out.write_all(&self.central)?;
        self.out.write_all(&END.to_le_bytes())?;
        self.out.write_all(&[0; 4])?;
        self.out.write_all(&self.count.to_le_bytes())?;
        self.out.write_all(&self.count.to_le_bytes())?;
        self.out.write_all(&size.to_le_bytes())?;
        self.out.write_all(&offset.to_le_bytes())?;
        self.out.write_all(&[0; 2])?;
        self.out.flush()?;
        Ok(self.out)
    }
}

struct Entry {
    name: String,
    offset: u64,
    size: u64,
    crc: u32,
}

/// Reads the zips that `create` writes. Zips packed again by another tool are refused when they use compression.
struct ZipReader {
    file: File,
    entries: Vec<Entry>,
}

impl ZipReader {
    fn open(path: &Path) -> AppResult<Self> {
        let mut file = File::open(path)?;
        let len = file.metadata()?.len();
        if len < END_LEN as u64 {
            return Err(bad());
        }
        file.seek(SeekFrom::Start(len - END_LEN as u64))?;
        let mut end = [0u8; END_LEN];
        file.read_exact(&mut end)?;
        if u32_at(&end, 0) != END {
            return Err(bad());
        }
        let count = usize::from(u16_at(&end, 10));
        let (size, offset) = (u64::from(u32_at(&end, 12)), u64::from(u32_at(&end, 16)));
        if count > MAX_ENTRIES || offset + size > len {
            return Err(bad());
        }
        file.seek(SeekFrom::Start(offset))?;
        let mut central = vec![0u8; size as usize];
        file.read_exact(&mut central)?;
        let mut entries = Vec::with_capacity(count);
        let mut at = 0usize;
        let mut total = 0u64;
        for _ in 0..count {
            let head = central.get(at..at + CENTRAL_LEN).ok_or_else(bad)?;
            let (method, crc) = (u16_at(head, 10), u32_at(head, 16));
            let (packed, size) = (u64::from(u32_at(head, 20)), u64::from(u32_at(head, 24)));
            let name_len = usize::from(u16_at(head, 28));
            let rest = usize::from(u16_at(head, 30)) + usize::from(u16_at(head, 32));
            let name = central
                .get(at + CENTRAL_LEN..at + CENTRAL_LEN + name_len)
                .and_then(|bytes| std::str::from_utf8(bytes).ok())
                .ok_or_else(bad)?
                .to_owned();
            at += CENTRAL_LEN + name_len + rest;
            total += size;
            if u32_at(head, 0) != CENTRAL || method != 0 || packed != size || size > MAX_FILE_BYTES {
                return Err(bad());
            }
            entries.push(Entry {
                name,
                offset: u64::from(u32_at(head, 42)),
                size,
                crc,
            });
        }
        if total > MAX_TOTAL_BYTES {
            return Err(bad());
        }
        Ok(Self { file, entries })
    }

    fn read(&mut self, index: usize) -> AppResult<Vec<u8>> {
        let entry = &self.entries[index];
        let mut head = [0u8; LOCAL_LEN as usize];
        self.file.seek(SeekFrom::Start(entry.offset))?;
        self.file.read_exact(&mut head).map_err(|_| bad())?;
        if u32_at(&head, 0) != LOCAL {
            return Err(bad());
        }
        let skip = i64::from(u16_at(&head, 26)) + i64::from(u16_at(&head, 28));
        self.file.seek(SeekFrom::Current(skip))?;
        let mut bytes = vec![0u8; entry.size as usize];
        self.file.read_exact(&mut bytes).map_err(|_| bad())?;
        if crc32(&bytes) != entry.crc {
            return Err(bad());
        }
        Ok(bytes)
    }

    fn info(&mut self) -> AppResult<Info> {
        let index = self.entries.iter().position(|e| e.name == INFO).ok_or_else(bad)?;
        let info: Info = serde_json::from_slice(&self.read(index)?).map_err(|_| bad())?;
        if info.app != APP {
            return Err(bad());
        }
        if info.format > FORMAT {
            return Err(AppError::bad_request(i18n::t("errors.backupNewer")));
        }
        Ok(info)
    }
}

fn u16_at(bytes: &[u8], at: usize) -> u16 {
    u16::from_le_bytes([bytes[at], bytes[at + 1]])
}

fn u32_at(bytes: &[u8], at: usize) -> u32 {
    u32::from_le_bytes([bytes[at], bytes[at + 1], bytes[at + 2], bytes[at + 3]])
}

/// Writes a backup of `data_dir` to `target`. A half-written file never takes the place of `target`.
pub fn create(data_dir: &Path, target: &Path, version: &str, created: i64) -> AppResult<Info> {
    let files = collect(data_dir)?;
    let notes = fs::read(data_dir.join("notes.json"))
        .ok()
        .and_then(|bytes| serde_json::from_slice::<serde_json::Value>(&bytes).ok())
        .and_then(|state| state["notes"].as_array().map(Vec::len))
        .unwrap_or(0);
    let info = Info {
        app: APP.to_owned(),
        format: FORMAT,
        version: version.to_owned(),
        created,
        notes,
        pets: files.iter().filter(|(name, _)| name.ends_with("/pet.json")).count(),
    };
    if let Some(parent) = target.parent() {
        fs::create_dir_all(parent)?;
    }
    let tmp = target.with_extension("zip.tmp");
    let written = (|| -> AppResult<()> {
        let mut zip = ZipWriter::new(BufWriter::new(File::create(&tmp)?));
        zip.add(INFO, &serde_json::to_vec_pretty(&info)?)?;
        for (name, path) in &files {
            zip.add(name, &fs::read(path)?)?;
        }
        zip.finish()?.get_ref().sync_all()?;
        fs::rename(&tmp, target)?;
        Ok(())
    })();
    if written.is_err() {
        let _ = fs::remove_file(&tmp);
    }
    written.map(|()| info)
}

/// What the backup at `path` holds, without unpacking it.
pub fn inspect(path: &Path) -> AppResult<Info> {
    ZipReader::open(path)?.info()
}

/// Checks the backup at `path` and unpacks it beside the data, ready for `apply_pending`. The data in use stays as it is.
pub fn stage(data_dir: &Path, path: &Path) -> AppResult<Info> {
    let mut zip = ZipReader::open(path)?;
    let info = zip.info()?;
    let (tmp, ready) = (data_dir.join(UNPACKING), data_dir.join(READY));
    remove_dir(&tmp)?;
    let unpacked = (|| -> AppResult<()> {
        fs::create_dir_all(&tmp)?;
        for index in 0..zip.entries.len() {
            let name = zip.entries[index].name.clone();
            if !is_ours(&name) {
                continue;
            }
            let bytes = zip.read(index)?;
            // The stores start empty when a file is broken, which would look like lost data.
            if name.ends_with(".json") && serde_json::from_slice::<serde::de::IgnoredAny>(&bytes).is_err() {
                return Err(bad());
            }
            let file = tmp.join(&name);
            if let Some(parent) = file.parent() {
                fs::create_dir_all(parent)?;
            }
            fs::write(file, bytes)?;
        }
        remove_dir(&ready)?;
        fs::rename(&tmp, &ready)?;
        Ok(())
    })();
    if unpacked.is_err() {
        let _ = remove_dir(&tmp);
    }
    unpacked.map(|()| info)
}

fn remove_dir(dir: &Path) -> io::Result<()> {
    match fs::remove_dir_all(dir) {
        Err(e) if e.kind() != io::ErrorKind::NotFound => Err(e),
        _ => Ok(()),
    }
}

fn items() -> impl Iterator<Item = &'static str> {
    FILES.into_iter().chain([TACKLE_COPY, IMAGES, PETS])
}

/// Moves every item found in `from` to `to`.
fn move_items(from: &Path, to: &Path) -> io::Result<()> {
    for item in items() {
        let source = from.join(item);
        if source.try_exists()? {
            fs::rename(source, to.join(item))?;
        }
    }
    Ok(())
}

/// Finishes a restore prepared by `stage`. Call it before any store loads. Every step can run again after the computer
/// went down half-way, and a step that fails puts the old data back.
pub fn apply_pending(data_dir: &Path) -> io::Result<bool> {
    let (ready, moving) = (data_dir.join(READY), data_dir.join(MOVING));
    let (old_moving, old) = (data_dir.join(OLD_MOVING), data_dir.join(OLD));
    if ready.try_exists()? {
        fs::create_dir_all(&old_moving)?;
        if let Err(e) = move_items(data_dir, &old_moving).and_then(|()| fs::rename(&ready, &moving)) {
            move_items(&old_moving, data_dir)?;
            remove_dir(&old_moving)?;
            remove_dir(&ready)?;
            return Err(e);
        }
    }
    let restoring = moving.try_exists()?;
    if restoring {
        if let Err(e) = move_items(&moving, data_dir) {
            // Clear what already moved in, then put the old data back.
            move_items(data_dir, &moving)?;
            move_items(&old_moving, data_dir)?;
            remove_dir(&moving)?;
            remove_dir(&old_moving)?;
            return Err(e);
        }
        remove_dir(&moving)?;
    }
    if old_moving.try_exists()? {
        remove_dir(&old)?;
        fs::rename(&old_moving, &old)?;
    }
    Ok(restoring)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn temp(name: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!("tinyworld-backup-{}-{name}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).unwrap();
        dir
    }

    fn fill(dir: &Path, notes: &str) {
        fs::create_dir_all(dir.join("notes-images")).unwrap();
        fs::create_dir_all(dir.join("pets/u-boba")).unwrap();
        fs::write(dir.join("notes.json"), notes).unwrap();
        fs::write(dir.join("settings.json"), r#"{"size":1.5}"#).unwrap();
        fs::write(dir.join("notes-images/a1.png"), [0u8, 1, 2, 255]).unwrap();
        fs::write(dir.join("pets/u-boba/pet.json"), "{}").unwrap();
        fs::write(dir.join("pets/u-boba/atlas.webp"), vec![7u8; 5000]).unwrap();
        fs::write(dir.join("tinyworld.log"), "private").unwrap();
        fs::write(dir.join("ipc.json"), r#"{"token":"secret"}"#).unwrap();
        fs::write(dir.join(crate::work::FILE), "tasks").unwrap();
    }

    const NOTES: &str = r#"{"notes":[{"id":"1","text":"mua sữa"},{"id":"2"}]}"#;

    fn read(dir: &Path, name: &str) -> String {
        fs::read_to_string(dir.join(name)).unwrap()
    }

    #[test]
    fn crc_matches_the_standard_check_value() {
        assert_eq!(crc32(b"123456789"), 0xcbf4_3926);
    }

    #[test]
    fn a_backup_restores_on_another_computer() {
        let (from, to) = (temp("from"), temp("to"));
        fill(&from, NOTES);
        let zip = from.join("out/backup.zip");
        let info = create(&from, &zip, "0.2.0", 42).unwrap();
        assert_eq!((info.notes, info.pets), (2, 1));
        assert_eq!(inspect(&zip).unwrap(), info);
        let raw = fs::read(&zip).unwrap();
        for secret in ["private", "secret", "tasks", crate::work::FILE] {
            assert!(!raw.windows(secret.len()).any(|w| w == secret.as_bytes()), "{secret}");
        }

        fs::write(to.join("notes.json"), r#"{"notes":[]}"#).unwrap();
        fs::write(to.join("tackle.json"), "{}").unwrap();
        fs::write(to.join("tackle.restore.json"), "{}").unwrap();
        stage(&to, &zip).unwrap();
        assert_eq!(
            read(&to, "notes.json"),
            r#"{"notes":[]}"#,
            "nothing changes before the restart"
        );
        assert!(apply_pending(&to).unwrap());
        assert_eq!(read(&to, "notes.json"), NOTES);
        assert_eq!(fs::read(to.join("notes-images/a1.png")).unwrap(), [0, 1, 2, 255]);
        assert_eq!(fs::read(to.join("pets/u-boba/atlas.webp")).unwrap().len(), 5000);
        assert!(!to.join("tackle.json").exists() && !to.join("tackle.restore.json").exists());
        assert_eq!(read(&to, "before-restore/notes.json"), r#"{"notes":[]}"#);
        assert!(to.join("before-restore/tackle.restore.json").exists());
        assert!(!apply_pending(&to).unwrap(), "only once");
        assert_eq!(read(&to, "notes.json"), NOTES);
        for dir in [from, to] {
            fs::remove_dir_all(dir).unwrap();
        }
    }

    #[test]
    fn a_restore_cut_off_half_way_finishes_at_the_next_start() {
        let dir = temp("cut");
        fill(&dir, NOTES);
        let zip = dir.join("backup.zip");
        create(&dir, &zip, "0.2.0", 1).unwrap();
        let changed = r#"{"notes":[{"id":"9"}]}"#;

        // Off while the old data was moving out.
        fs::write(dir.join("notes.json"), changed).unwrap();
        stage(&dir, &zip).unwrap();
        fs::create_dir_all(dir.join(OLD_MOVING)).unwrap();
        fs::rename(dir.join("notes.json"), dir.join(OLD_MOVING).join("notes.json")).unwrap();
        assert!(apply_pending(&dir).unwrap());
        assert_eq!(read(&dir, "notes.json"), NOTES);
        assert_eq!(read(&dir, "before-restore/notes.json"), changed);
        assert_eq!(read(&dir, "before-restore/settings.json"), r#"{"size":1.5}"#);

        // Off while the new data was moving in.
        fs::write(dir.join("notes.json"), changed).unwrap();
        stage(&dir, &zip).unwrap();
        fs::create_dir_all(dir.join(OLD_MOVING)).unwrap();
        move_items(&dir, &dir.join(OLD_MOVING)).unwrap();
        fs::rename(dir.join(READY), dir.join(MOVING)).unwrap();
        fs::rename(dir.join(MOVING).join("notes.json"), dir.join("notes.json")).unwrap();
        assert!(apply_pending(&dir).unwrap());
        assert_eq!(read(&dir, "notes.json"), NOTES);
        assert_eq!(read(&dir, "settings.json"), r#"{"size":1.5}"#);
        assert_eq!(read(&dir, "before-restore/notes.json"), changed);
        fs::remove_dir_all(dir).unwrap();
    }

    fn zip_with(path: &Path, entries: &[(&str, &[u8])]) {
        let mut zip = ZipWriter::new(File::create(path).unwrap());
        for (name, bytes) in entries {
            zip.add(name, bytes).unwrap();
        }
        zip.finish().unwrap();
    }

    #[test]
    fn broken_or_foreign_files_leave_the_data_alone() {
        let dir = temp("bad");
        fill(&dir, NOTES);
        let good = dir.join("good.zip");
        create(&dir, &good, "0.2.0", 1).unwrap();
        let info = serde_json::to_vec(&inspect(&good).unwrap()).unwrap();
        let bad = dir.join("bad.zip");
        let refused = |what: &str| {
            assert!(stage(&dir, &bad).is_err(), "{what}");
            assert!(!dir.join(READY).exists() && !dir.join(UNPACKING).exists(), "{what}");
        };

        fs::write(&bad, "not a zip at all, just some text").unwrap();
        refused("text");
        zip_with(&bad, &[("notes.json", b"{}")]);
        refused("no backup.json");
        zip_with(&bad, &[(INFO, &info), ("notes.json", b"{ broken")]);
        refused("broken JSON");
        let newer = String::from_utf8(info.clone())
            .unwrap()
            .replace("\"format\":1", "\"format\":2");
        zip_with(&bad, &[(INFO, newer.as_bytes())]);
        refused("newer format");
        let mut bytes = fs::read(&good).unwrap();
        let at = bytes.windows(3).position(|w| w == [7, 7, 7]).unwrap();
        bytes[at] = 8;
        fs::write(&bad, &bytes).unwrap();
        refused("damaged picture");
        bytes.truncate(bytes.len() / 2);
        fs::write(&bad, &bytes).unwrap();
        refused("cut off");
        assert_eq!(read(&dir, "notes.json"), NOTES);
        fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn a_crafted_zip_cannot_write_elsewhere() {
        for name in [
            "../evil.json",
            "pets/../evil",
            "pets/u-a/../../evil",
            "pets/c-boggo/pet.json",
            "notes-images/a.png:stream",
            "notes-images/..",
            "C:/evil",
            "ipc.json",
            "restore.ready/notes.json",
        ] {
            assert!(!is_ours(name), "{name}");
        }
        let dir = temp("crafted");
        fill(&dir, NOTES);
        let good = dir.join("good.zip");
        create(&dir, &good, "0.2.0", 1).unwrap();
        let info = serde_json::to_vec(&inspect(&good).unwrap()).unwrap();
        let zip = dir.join("crafted.zip");
        zip_with(&zip, &[(INFO, &info), ("../evil.json", b"{}"), ("notes.json", b"{}")]);
        stage(&dir, &zip).unwrap();
        assert!(!dir.parent().unwrap().join("evil.json").exists());
        assert_eq!(fs::read_dir(dir.join(READY)).unwrap().count(), 1);
        fs::remove_dir_all(dir).unwrap();
    }
}
