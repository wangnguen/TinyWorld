//! Puts what is in an archive into a folder of its own beside it. The names in an archive come from strangers: they may
//! point anywhere, or be ones Windows cannot have. Everything about them is settled before the first file is written, and
//! the folder only gets its name once all of it is there.

use super::output::{NAMES, beside, is_long, move_to_free, room, stem};
use super::{Outcome, Reason, Secret, Told, Trouble, extension, seven, unzip, worker};
use std::collections::HashSet;
use std::ffi::OsString;
use std::fs::{self, File};
use std::io::{ErrorKind, Read, Write};
use std::path::{Component, Path, PathBuf};
use std::sync::atomic::{AtomicU32, Ordering};
use std::time::{Duration, SystemTime};

/// A drive keeps this much free, or a tenth of what it has left when that is less.
const SPARE: u64 = 1 << 30;
/// What Windows writes beside a download, so that programs in it are not started without a question.
const ORIGIN: &str = ":Zone.Identifier";
const ORIGIN_MOST: u64 = 64 << 10;
/// What macOS packs beside the files, of no use here.
const MAC: &str = "__MACOSX";

static COUNT: AtomicU32 = AtomicU32::new(0);

/// What an archive says about one of the files or folders in it.
#[derive(Debug, Clone)]
pub(super) struct Item {
    pub name: String,
    pub folder: bool,
    pub bytes: u64,
}

/// The new folder, and the bytes in it. `Reason::Locked` without the right `secret` for an archive that has one.
pub(super) fn unpack(path: &Path, secret: Option<&Secret>, done: &mut dyn FnMut(f32)) -> Outcome<(PathBuf, u64)> {
    match extension(path).as_str() {
        "7z" => seven::unpack(path, secret, done),
        _ => unzip::unpack(path, secret, done),
    }
}

/// Needs a password.
pub(super) fn is_locked(path: &Path) -> bool {
    match extension(path).as_str() {
        "7z" => seven::is_locked(path),
        _ => unzip::is_locked(path),
    }
}

/// The folder while it is filled.
pub(super) struct Target {
    path: PathBuf,
    dir: PathBuf,
    /// The name it gets.
    name: String,
    /// Everything is in a folder already, which then needs none around it.
    inner: Option<PathBuf>,
    /// Where each item goes, below `path`. `None` for what is left out.
    places: Vec<Option<PathBuf>>,
    origin: Option<Vec<u8>>,
    total: u64,
    written: u64,
}

impl Target {
    /// Refuses what should not or cannot be unpacked; nothing is written then.
    pub fn new(archive: &Path, items: &[Item]) -> Outcome<Self> {
        let dir = beside(archive).to_owned();
        let places = places(items)?;
        if places.iter().all(Option::is_none) {
            return Err(Reason::Hollow.into());
        }
        let inner = around(items, &places);
        let name = inner
            .as_ref()
            .map_or_else(|| clean(&stem(archive)), |inner| inner.to_string_lossy().into_owned());
        for (item, place) in items.iter().zip(&places) {
            let Some(place) = place else { continue };
            let whole = if inner.is_some() {
                dir.join(place)
            } else {
                dir.join(&name).join(place)
            };
            if is_long(&whole, item.folder) {
                return Err(Trouble::new(Reason::Deep, whole.display()));
            }
        }
        let kept = items.iter().zip(&places).filter(|(_, place)| place.is_some());
        let total = kept.fold(0u64, |sum, (item, _)| sum.saturating_add(item.bytes));
        if room(&dir).is_some_and(|room| room.saturating_sub(total) < SPARE.min(room / 10)) {
            return Err(Trouble::new(Reason::Full, format!("{total} bytes in the archive")));
        }
        let number = COUNT.fetch_add(1, Ordering::Relaxed);
        let path = dir.join(format!("~tinyworld-{}-{number}", std::process::id()));
        worker::tell(&Told::Writing(path.clone()));
        fs::create_dir(&path)?;
        Ok(Self {
            path,
            dir,
            name,
            inner,
            places,
            origin: origin(archive),
            total,
            written: 0,
        })
    }

    /// Whether the item `index` is wanted at all.
    pub fn wants(&self, index: usize) -> bool {
        self.places.get(index).is_some_and(Option::is_some)
    }

    pub fn folder(&self, index: usize) -> Outcome<()> {
        if let Some(Some(place)) = self.places.get(index) {
            fs::create_dir_all(self.path.join(place))?;
        }
        Ok(())
    }

    /// Writes the file `index`, which has exactly as many bytes as its archive says.
    pub fn file(
        &mut self,
        index: usize,
        item: &Item,
        modified: Option<SystemTime>,
        from: &mut dyn Read,
        done: &mut dyn FnMut(f32),
    ) -> Outcome<()> {
        let Some(Some(place)) = self.places.get(index) else {
            return Ok(());
        };
        let path = self.path.join(place);
        fs::create_dir_all(beside(&path))?;
        let mut file = File::create_new(&path)?;
        let mut buffer = vec![0; 256 << 10];
        let mut left = item.bytes;
        loop {
            if worker::is_stopped() {
                return Err(Trouble::new(Reason::Unknown, "not wanted any more"));
            }
            let count = from.read(&mut buffer).map_err(broken(&item.name))?;
            if count == 0 {
                break;
            }
            left = (left.checked_sub(count as u64)).ok_or_else(|| wrong(&item.name, "larger than it says"))?;
            file.write_all(&buffer[..count])?;
            self.written += count as u64;
            done((self.written as f64 / self.total.max(1) as f64) as f32);
        }
        if left > 0 {
            return Err(wrong(&item.name, "shorter than it says"));
        }
        if let Some(origin) = &self.origin {
            // Not every kind of drive can keep it.
            let _ = fs::write(with(&path, ORIGIN), origin);
        }
        if let Some(modified) = modified {
            let _ = file.set_modified(modified);
        }
        Ok(())
    }

    /// Everything is there: the folder gets its name.
    pub fn keep(self) -> Outcome<(PathBuf, u64)> {
        /// Virus scanners look into new files, and a folder with an open file cannot be renamed.
        const TRIES: u32 = 50;
        if worker::is_stopped() {
            return Err(Trouble::new(Reason::Unknown, "not wanted any more"));
        }
        let from = self
            .inner
            .as_ref()
            .map_or_else(|| self.path.clone(), |inner| self.path.join(inner));
        let mut tries = 0;
        loop {
            match move_to_free(&from, &self.dir, &self.name, "") {
                Err(e) if e.kind() == ErrorKind::PermissionDenied && tries < TRIES => {
                    tries += 1;
                    std::thread::sleep(Duration::from_millis(100));
                }
                moved => return Ok((moved?, self.written)),
            }
        }
    }
}

/// Without `keep` nothing is left behind.
impl Drop for Target {
    fn drop(&mut self) {
        const TRIES: u32 = 10;
        for _ in 0..TRIES {
            if !self.path.exists() || fs::remove_dir_all(&self.path).is_ok() {
                return;
            }
            std::thread::sleep(Duration::from_millis(100));
        }
    }
}

/// While reading the file `name` of an archive.
fn broken(name: &str) -> impl Fn(std::io::Error) -> Trouble {
    move |e| Trouble::new(Reason::Read, format!("{name}: {e}"))
}

pub(super) fn wrong(name: &str, what: &str) -> Trouble {
    Trouble::new(Reason::Read, format!("{name}: {what}"))
}

fn with(path: &Path, more: &str) -> PathBuf {
    let mut name = OsString::from(path);
    name.push(more);
    name.into()
}

fn origin(archive: &Path) -> Option<Vec<u8>> {
    let mut origin = Vec::new();
    let file = File::open(with(archive, ORIGIN)).ok()?;
    file.take(ORIGIN_MOST).read_to_end(&mut origin).ok()?;
    Some(origin)
}

/// Where everything goes, below the new folder.
fn places(items: &[Item]) -> Outcome<Vec<Option<PathBuf>>> {
    let mut taken = HashSet::new();
    let key = |place: &Path| place.to_string_lossy().to_lowercase();
    let mut places = Vec::with_capacity(items.len());
    for item in items {
        let mut place = PathBuf::new();
        for part in item.name.split(['/', '\\']).filter(|part| !matches!(*part, "" | ".")) {
            if part == ".." {
                return Err(Trouble::new(Reason::Unsafe, &item.name));
            }
            place.push(clean(part));
        }
        if place.as_os_str().is_empty() || place.starts_with(MAC) {
            places.push(None);
            continue;
        }
        if !item.folder {
            // Other systems tell "a.txt" from "A.txt".
            let (stem, ext) = (stem_of(&place), ending_of(&place));
            let mut number = 1;
            while !taken.insert(key(&place)) {
                number += 1;
                if number > NAMES {
                    return Err(wrong(&item.name, "is there too often"));
                }
                place.set_file_name(format!("{stem} ({number}){ext}"));
            }
        }
        places.push(Some(place));
    }
    Ok(places)
}

fn stem_of(place: &Path) -> String {
    place.file_stem().unwrap_or_default().to_string_lossy().into_owned()
}

fn ending_of(place: &Path) -> String {
    (place.extension()).map_or_else(String::new, |ext| format!(".{}", ext.to_string_lossy()))
}

/// The folder that holds everything else.
fn around(items: &[Item], places: &[Option<PathBuf>]) -> Option<PathBuf> {
    let mut found: Option<PathBuf> = None;
    for (item, place) in items.iter().zip(places) {
        let Some(place) = place else { continue };
        let mut parts = place.components();
        let Some(Component::Normal(first)) = parts.next() else {
            return None;
        };
        if parts.next().is_none() && !item.folder {
            return None;
        }
        match &found {
            Some(found) if found.to_string_lossy().to_lowercase() != first.to_string_lossy().to_lowercase() => {
                return None;
            }
            Some(_) => {}
            None => found = Some(first.into()),
        }
    }
    found
}

/// `part` of a path as a name that Windows can have.
fn clean(part: &str) -> String {
    const DEVICES: [&str; 6] = ["CON", "PRN", "AUX", "NUL", "CONIN$", "CONOUT$"];
    // With a colon it would be something hidden beside a file.
    let mut name: String = (part.chars())
        .map(|c| {
            if c.is_control() || r#"<>:"/\|?*"#.contains(c) {
                '_'
            } else {
                c
            }
        })
        .collect();
    // Windows leaves these out at the end, and the name would then stand for another file.
    let end = name.trim_end_matches([' ', '.']).len();
    if end < name.len() {
        name.truncate(end);
        name.push('_');
    }
    let device = name.split('.').next().unwrap_or_default().trim_end().to_uppercase();
    let numbered = |start: &str| {
        let number = device.strip_prefix(start).unwrap_or_default();
        number.chars().count() == 1 && number.chars().all(|c| c.is_ascii_digit() || "¹²³".contains(c))
    };
    if name.is_empty() || DEVICES.contains(&device.as_str()) || numbered("COM") || numbered("LPT") {
        name.insert(0, '_');
    }
    name
}

#[cfg(test)]
mod tests {
    use super::super::output::tests::Folder;
    use super::*;

    fn item(name: &str, bytes: u64) -> Item {
        Item {
            name: name.into(),
            folder: name.ends_with('/'),
            bytes,
        }
    }

    fn placed(names: &[&str]) -> Vec<Option<String>> {
        let items: Vec<Item> = names.iter().map(|name| item(name, 0)).collect();
        let places = places(&items).unwrap();
        (places.iter())
            .map(|place| place.as_ref().map(|p| p.to_string_lossy().replace('\\', "/")))
            .collect()
    }

    #[test]
    fn no_name_leads_out_of_the_folder() {
        for name in ["../a", "a/../../b", r"..\a", r"a\..\..\b", "/../a"] {
            assert_eq!(places(&[item(name, 0)]).unwrap_err().reason, Reason::Unsafe, "{name}");
        }
        for (name, place) in [
            ("/etc/a", "etc/a"),
            (r"C:\Windows\a", "C_/Windows/a"),
            (r"\\server\share\a", "server/share/a"),
            ("a.txt:hidden", "a.txt_hidden"),
            ("./a//b", "a/b"),
            (".../a", "_/a"),
        ] {
            assert_eq!(placed(&[name]), [Some(place.to_owned())], "{name}");
        }
    }

    #[test]
    fn names_become_ones_that_windows_can_have() {
        for (name, clean_name) in [
            ("Bánh mì.txt", "Bánh mì.txt"),
            (".env", ".env"),
            ("a?b*.txt", "a_b_.txt"),
            ("a. .", "a_"),
            ("nul", "_nul"),
            ("Con.tar.gz", "_Con.tar.gz"),
            ("COM1.txt", "_COM1.txt"),
            ("LPT²", "_LPT²"),
            ("COMMON", "COMMON"),
            ("com10", "com10"),
            ("a\nb", "a_b"),
        ] {
            assert_eq!(clean(name), clean_name);
        }
    }

    #[test]
    fn files_that_only_differ_in_case_both_stay() {
        assert_eq!(
            placed(&["a/B.txt", "A/b.txt", "a/b.TXT", "__MACOSX/a/._B.txt", "/"]),
            [
                Some("a/B.txt".into()),
                Some("A/b (2).txt".into()),
                Some("a/b (3).TXT".into()),
                None,
                None
            ]
        );
    }

    #[test]
    fn a_folder_around_everything_is_enough() {
        let inner = |names: &[&str]| {
            let items: Vec<Item> = names.iter().map(|name| item(name, 0)).collect();
            around(&items, &places(&items).unwrap()).map(|inner| inner.to_string_lossy().into_owned())
        };
        assert_eq!(inner(&["a/", "a/b.txt", "A/c/d.txt"]), Some("a".into()));
        assert_eq!(inner(&["a/b.txt", "__MACOSX/a/._b.txt"]), Some("a".into()));
        assert_eq!(inner(&["a/b.txt", "c.txt"]), None);
        assert_eq!(inner(&["a/b.txt", "c/d.txt"]), None);
        assert_eq!(inner(&["a.txt"]), None);
    }

    #[test]
    fn what_does_not_fit_is_refused_before_anything_is_written() {
        let folder = Folder::new("unpack-room");
        let archive = folder.write("a.zip", b"");
        let refused = |items: &[Item]| Target::new(&archive, items).err().unwrap().reason;
        assert_eq!(refused(&[item("a", u64::MAX / 2), item("b", u64::MAX)]), Reason::Full);
        assert_eq!(refused(&[]), Reason::Hollow);
        assert_eq!(refused(&[item("__MACOSX/a", 1)]), Reason::Hollow);
        assert_eq!(refused(&[item(&"long/".repeat(60), 0)]), Reason::Deep);
        assert_eq!(folder.names(), ["a.zip"]);
    }

    #[test]
    fn a_file_has_as_many_bytes_as_its_archive_says() {
        let folder = Folder::new("unpack-bytes");
        let archive = folder.write("a.zip", b"");
        for (told, fits) in [(2, false), (3, true), (4, false)] {
            let items = [item("a.txt", told)];
            let mut target = Target::new(&archive, &items).unwrap();
            let written = target.file(0, &items[0], None, &mut &b"abc"[..], &mut |_| {});
            assert_eq!(written.is_ok(), fits, "{told}");
        }
        assert_eq!(folder.names(), ["a.zip"], "nothing stays without `keep`");
    }

    #[test]
    fn what_came_from_the_web_stays_marked() {
        let folder = Folder::new("unpack-web");
        let archive = folder.write("a.zip", b"");
        let mark = b"[ZoneTransfer]\r\nZoneId=3\r\n";
        fs::write(with(&archive, ORIGIN), mark).unwrap();
        let items = [item("setup.exe", 1)];
        let mut target = Target::new(&archive, &items).unwrap();
        target.file(0, &items[0], None, &mut &b"x"[..], &mut |_| {}).unwrap();
        let (made, bytes) = target.keep().unwrap();
        assert_eq!((made.file_name().unwrap().to_str(), bytes), (Some("a"), 1));
        assert_eq!(fs::read(with(&made.join("setup.exe"), ORIGIN)).unwrap(), mark);
    }

    /// Unpacks the archives in the folder `ARCHIVES`, such as those of 7-Zip itself.
    #[test]
    #[ignore = "needs archives of other programs"]
    fn archives_of_others() {
        for path in fs::read_dir(std::env::var("ARCHIVES").unwrap()).unwrap() {
            let path = path.unwrap().path();
            if path.is_file() {
                let secret = std::env::var("PASSWORD").ok().and_then(Secret::new);
                let made = unpack(&path, secret.as_ref(), &mut |_| {});
                println!("{}: {made:?}", path.file_name().unwrap().display());
            }
        }
    }
}
