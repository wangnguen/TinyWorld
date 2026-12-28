//! Results are written under a passing name first and only get their own when they are whole. Nothing is replaced: a name
//! that is taken gets a number.

use super::{Outcome, Reason, Told, Trouble, worker};
use std::ffi::OsString;
use std::io;
use std::os::windows::ffi::OsStrExt;
use std::path::{Component, Path, PathBuf, Prefix};
use std::sync::atomic::{AtomicBool, AtomicU32, Ordering};
use windows::Win32::Storage::FileSystem::{GetDiskFreeSpaceExW, MOVE_FILE_FLAGS, MoveFileExW};
use windows::core::{HSTRING, PCWSTR};

/// More tries than this for a free name make no sense.
pub(super) const NAMES: u32 = 1000;

static COUNT: AtomicU32 = AtomicU32::new(0);

/// A drive with less room than this, in bytes, has none for the next piece of a result.
const NO_ROOM: u64 = 8 << 20;

static WAS_FULL: AtomicBool = AtomicBool::new(false);

/// A result stayed unfinished on a drive without room. Codecs and drives of a network have other names for that.
pub(super) fn was_full() -> bool {
    WAS_FULL.load(Ordering::Relaxed)
}

/// The bytes that are left for files in `dir`.
pub(super) fn room(dir: &Path) -> Option<u64> {
    let mut free = 0;
    // SAFETY: the name and the number outlive the call.
    unsafe { GetDiskFreeSpaceExW(&HSTRING::from(dir), Some(&raw mut free), None, None) }.ok()?;
    Some(free)
}

pub(super) struct Output {
    /// Where to write.
    pub path: PathBuf,
    dir: PathBuf,
    stem: String,
    ext: String,
}

impl Output {
    /// A file in `dir` that will be called `stem.ext`.
    pub fn new(dir: &Path, stem: &str, ext: &str) -> Self {
        let number = COUNT.fetch_add(1, Ordering::Relaxed);
        let path = dir.join(format!("~tinyworld-{}-{number}.{ext}", std::process::id()));
        worker::tell(&Told::Writing(path.clone()));
        Self {
            path,
            dir: dir.to_owned(),
            stem: stem.to_owned(),
            ext: ext.to_owned(),
        }
    }

    pub fn bytes(&self) -> u64 {
        std::fs::metadata(&self.path).map_or(0, |m| m.len())
    }

    /// The file is whole: gives it its name.
    pub fn keep(self) -> Outcome<PathBuf> {
        if worker::is_stopped() {
            return Err(Trouble::new(Reason::Unknown, "not wanted any more"));
        }
        self.settle()?;
        move_to_free(&self.path, &self.dir, &self.stem, &self.ext).map_err(Trouble::from)
    }
}

impl Output {
    /// Waits until the file is on the drive: some take all of it and only tell afterwards that there was no room.
    fn settle(&self) -> Outcome<()> {
        let file = patiently(|| std::fs::File::options().write(true).open(&self.path))?;
        file.sync_all()?;
        if file.metadata()?.len() == 0 {
            return Err(Trouble::new(Reason::Write, "nothing was written"));
        }
        Ok(())
    }
}

/// Without `keep` nothing is left behind.
impl Drop for Output {
    fn drop(&mut self) {
        if self.path.exists() && room(&self.dir).is_some_and(|room| room < NO_ROOM) {
            WAS_FULL.store(true, Ordering::Relaxed);
        }
        let _ = patiently(|| std::fs::remove_file(&self.path));
    }
}

/// Moves `from` to `dir/stem.ext`, or `stem (2).ext` and so on when that is taken.
pub(super) fn move_to_free(from: &Path, dir: &Path, stem: &str, ext: &str) -> io::Result<PathBuf> {
    let dot = if ext.is_empty() { "" } else { "." };
    for number in 1..=NAMES {
        let name = if number == 1 {
            format!("{stem}{dot}{ext}")
        } else {
            format!("{stem} ({number}){dot}{ext}")
        };
        let to = dir.join(name);
        match patiently(|| rename_new(from, &to)) {
            Ok(()) => return Ok(to),
            Err(e) if e.kind() == io::ErrorKind::AlreadyExists || to.exists() => {}
            Err(e) => return Err(e),
        }
    }
    Err(io::ErrorKind::AlreadyExists.into())
}

/// Virus scanners and the like open what is new for a moment: tries again for a while when a file is in use.
fn patiently<T>(mut act: impl FnMut() -> io::Result<T>) -> io::Result<T> {
    const TRIES: u32 = 20;
    const SHARING_VIOLATION: i32 = 32;
    for _ in 0..TRIES {
        match act() {
            Err(e) if e.raw_os_error() == Some(SHARING_VIOLATION) => {
                std::thread::sleep(std::time::Duration::from_millis(100));
            }
            done => return done,
        }
    }
    act()
}

/// Renames without replacing anything, unlike `std::fs::rename`, and only within a drive: nothing is copied.
pub(super) fn rename_new(from: &Path, to: &Path) -> io::Result<()> {
    let wide = |path: &Path| -> io::Result<Vec<u16>> {
        Ok(unlimited(path)?
            .as_os_str()
            .encode_wide()
            .chain(std::iter::once(0))
            .collect())
    };
    let (from, to) = (wide(from)?, wide(to)?);
    // SAFETY: both names end in 0 and outlive the call.
    unsafe { MoveFileExW(PCWSTR(from.as_ptr()), PCWSTR(to.as_ptr()), MOVE_FILE_FLAGS(0)) }
        .map_err(|_| io::Error::last_os_error())
}

/// `path` in the form that may be longer than `LONGEST`.
fn unlimited(path: &Path) -> io::Result<PathBuf> {
    let path = std::path::absolute(path)?;
    let mut parts = path.components();
    let Some(Component::Prefix(prefix)) = parts.next() else {
        return Ok(path);
    };
    let mut start = match prefix.kind() {
        Prefix::Disk(_) => OsString::from(r"\\?\"),
        Prefix::UNC(..) => OsString::from(r"\\?\UNC"),
        _ => return Ok(path),
    };
    match prefix.kind() {
        // "\\server\share" goes on after "UNC" with one of its two backslashes.
        Prefix::UNC(server, share) => {
            for part in [server, share] {
                start.push(r"\");
                start.push(part);
            }
        }
        _ => start.push(prefix.as_os_str()),
    }
    start.push(parts.as_path());
    Ok(start.into())
}

/// Codecs and most programs open no longer path than this.
const LONGEST: usize = 259;

/// `path`, or a result called `name` beside it, is too long.
pub(super) fn is_deep(path: &Path, name: &str) -> bool {
    let long = |path: &Path| path.as_os_str().encode_wide().count();
    let dir = beside(path);
    // The result with its extension, and its name until it is whole.
    let result = long(&dir.join(name)) + ".jpeg".len();
    long(path)
        .max(result)
        .max(long(&dir.join("~tinyworld-4294967295-9999.jpeg")))
        > LONGEST
}

/// Explorer could not open `path` any more; a folder has to leave room for the names in it.
pub(super) fn is_long(path: &Path, folder: bool) -> bool {
    const FOLDER: usize = 247;
    path.as_os_str().encode_wide().count() > if folder { FOLDER } else { LONGEST }
}

/// The name of `path` without its extension.
pub(super) fn stem(path: &Path) -> String {
    let name = if path.is_dir() {
        path.file_name()
    } else {
        path.file_stem()
    };
    name.map_or_else(|| "TinyWorld".to_owned(), |name| name.to_string_lossy().into_owned())
}

/// The folder results of `path` go to.
pub(super) fn beside(path: &Path) -> &Path {
    path.parent().unwrap_or(path)
}

#[cfg(test)]
pub(super) mod tests {
    use super::*;

    /// A folder for one test, removed when it is over.
    pub struct Folder(pub PathBuf);

    impl Folder {
        pub fn new(name: &str) -> Self {
            let dir = std::env::temp_dir().join(format!("tinyworld-files-{name}-{}", std::process::id()));
            let _ = std::fs::remove_dir_all(&dir);
            std::fs::create_dir_all(&dir).unwrap();
            Self(dir)
        }

        pub fn write(&self, name: &str, bytes: &[u8]) -> PathBuf {
            let path = self.0.join(name);
            std::fs::create_dir_all(path.parent().unwrap()).unwrap();
            std::fs::write(&path, bytes).unwrap();
            path
        }

        pub fn names(&self) -> Vec<String> {
            let mut names: Vec<String> = std::fs::read_dir(&self.0)
                .unwrap()
                .map(|e| e.unwrap().file_name().into_string().unwrap())
                .collect();
            names.sort();
            names
        }
    }

    impl Drop for Folder {
        fn drop(&mut self) {
            let _ = std::fs::remove_dir_all(&self.0);
        }
    }

    #[test]
    fn names_may_be_longer_than_windows_usually_takes() {
        let folder = Folder::new("deep");
        let dir = folder.0.join("a".repeat(120)).join("b".repeat(120));
        std::fs::create_dir_all(&dir).unwrap();
        let from = dir.join("từ.txt");
        std::fs::write(&from, b"x").unwrap();
        assert!(is_deep(&from, "x") && !is_deep(&folder.0.join("a.jpg"), "a (small)"));
        let to = move_to_free(&from, &dir, &"c".repeat(60), "txt").unwrap();
        assert!(to.exists() && !from.exists());
        for (path, whole) in [
            (r"C:\a\b.txt", r"\\?\C:\a\b.txt"),
            (r"\\server\share\b.txt", r"\\?\UNC\server\share\b.txt"),
            (r"\\?\C:\a", r"\\?\C:\a"),
        ] {
            assert_eq!(unlimited(Path::new(path)).unwrap(), Path::new(whole));
        }
    }

    #[test]
    fn an_empty_result_is_not_kept() {
        let folder = Folder::new("empty");
        let out = Output::new(&folder.0, "Bánh", "jpg");
        std::fs::write(&out.path, b"").unwrap();
        assert_eq!(out.keep().unwrap_err().reason, Reason::Write);
        assert!(folder.names().is_empty());
        assert!(room(&folder.0).unwrap() > 0 && room(&folder.0.join("gone")).is_none());
    }

    #[test]
    fn a_result_never_replaces_a_file_and_leaves_nothing_when_dropped() {
        let folder = Folder::new("output");
        folder.write("Bánh.zip", b"old");
        let out = Output::new(&folder.0, "Bánh", "zip");
        std::fs::write(&out.path, b"new").unwrap();
        let kept = out.keep().unwrap();
        assert_eq!(kept.file_name().unwrap(), "Bánh (2).zip");
        assert_eq!(std::fs::read(folder.0.join("Bánh.zip")).unwrap(), b"old");
        let out = Output::new(&folder.0, "Bánh", "zip");
        std::fs::write(&out.path, b"half").unwrap();
        drop(out);
        assert_eq!(folder.names(), ["Bánh (2).zip", "Bánh.zip"]);
    }
}
