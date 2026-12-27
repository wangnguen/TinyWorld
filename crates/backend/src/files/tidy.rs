//! Sorts the files of a folder into folders by kind, and puts them back.
//!
//! Only files right in the folder move, never what is in folders there. Nothing is deleted or replaced: copies of the same
//! file go to a folder of their own. The list of moves is on disk before the first one happens, so that a tidying cut off
//! half-way can be undone too.

use super::output::{move_to_free, rename_new};
use super::worker::note;
use super::{Group, Kind, Outcome, Reason, Saved, Trouble, extension, kind_of_name, real_name, spellings};
use crate::i18n::Lang;
use crate::storage::write_atomic;
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use std::collections::{BTreeMap, HashMap, HashSet};
use std::fs::{self, File};
use std::io::{self, Read};
use std::os::windows::fs::MetadataExt;
use std::path::{Path, PathBuf};

const FILE: &str = "tidied.json";
/// Folders whose tidying can still be undone.
const KEPT: usize = 20;
/// Names in the preview.
const SOME: usize = 3;
const HIDDEN_OR_SYSTEM: u32 = 0x2 | 0x4;
/// Not on this computer yet: reading it to compare would download it.
const ELSEWHERE: u32 = 0x1000 | 0x0040_0000;

/// Files that tell of a project: moving things there would break it.
const PROJECT: [&str; 11] = [
    ".git",
    ".hg",
    ".svn",
    ".vscode",
    ".idea",
    "package.json",
    "cargo.toml",
    "pyproject.toml",
    "node_modules",
    "makefile",
    "cmakelists.txt",
];
const PROJECT_FILES: [&str; 4] = ["sln", "csproj", "vcxproj", "uproject"];

/// The folders files go to, in this order.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
enum Sort {
    Pictures,
    Videos,
    Sounds,
    Documents,
    Archives,
    Programs,
    Copies,
}

impl Sort {
    fn of(path: &Path) -> Option<Self> {
        match (kind_of_name(path), extension(path).as_str()) {
            (Kind::Picture, _) | (_, "gif" | "svg" | "psd" | "ico" | "raw" | "dng" | "cr2" | "nef" | "arw") => {
                Some(Self::Pictures)
            }
            (Kind::Video, _) => Some(Self::Videos),
            (Kind::Audio, _) => Some(Self::Sounds),
            (Kind::Pdf, _)
            | (
                _,
                "doc" | "docx" | "xls" | "xlsx" | "csv" | "ppt" | "pptx" | "txt" | "rtf" | "odt" | "ods" | "odp" | "md"
                | "epub",
            ) => Some(Self::Documents),
            (_, "zip" | "rar" | "7z" | "tar" | "gz" | "xz" | "iso") => Some(Self::Archives),
            (_, "exe" | "msi" | "msix" | "appx" | "apk") => Some(Self::Programs),
            _ => None,
        }
    }

    fn name(self, lang: Lang) -> String {
        lang.t(&format!(
            "files.folders.{}",
            match self {
                Self::Pictures => "pictures",
                Self::Videos => "videos",
                Self::Sounds => "sounds",
                Self::Documents => "documents",
                Self::Archives => "archives",
                Self::Programs => "programs",
                Self::Copies => "copies",
            }
        ))
    }
}

/// One tidied folder, enough to put everything back.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
struct Tidied {
    folder: PathBuf,
    /// Where each file was and is, both within the folder.
    moves: Vec<(PathBuf, PathBuf)>,
    /// Folders that were made for it.
    made: Vec<PathBuf>,
}

fn load(data_dir: &Path) -> Vec<Tidied> {
    fs::read(data_dir.join(FILE))
        .ok()
        .and_then(|bytes| serde_json::from_slice(&bytes).ok())
        .unwrap_or_default()
}

fn save(data_dir: &Path, list: &[Tidied]) -> Outcome<()> {
    let bytes = serde_json::to_vec(list).map_err(|e| Trouble::new(Reason::Unknown, e))?;
    let path = data_dir.join(FILE);
    write_atomic(&path, &bytes).map_err(|e| Trouble::new(Reason::Unknown, e.message))?;
    // On the disk before the first file moves.
    File::options().write(true).open(path)?.sync_all()?;
    Ok(())
}

/// A list that cannot be read is set aside instead of being replaced by an empty one.
fn keep_unreadable(data_dir: &Path) {
    let path = data_dir.join(FILE);
    if fs::read(&path).is_ok_and(|bytes| serde_json::from_slice::<Vec<Tidied>>(&bytes).is_err()) {
        let moved = fs::rename(&path, path.with_extension("unreadable.json"));
        note(format!(
            "the list of tidied folders cannot be read, set aside: {moved:?}"
        ));
    }
}

/// Only one worker tidies or puts back at a time, the next one waits: they share the list on disk, and a folder may be
/// dropped again while it is still being tidied. Unlocked when it goes.
fn alone() -> Option<File> {
    let lock = File::create(std::env::temp_dir().join("tinyworld-tidied.lock")).and_then(|file| {
        file.lock()?;
        Ok(file)
    });
    lock.inspect_err(|e| note(format!("list of tidied folders not locked: {e}")))
        .ok()
}

fn change(data_dir: &Path, how: impl FnOnce(&mut Vec<Tidied>)) -> Outcome<()> {
    keep_unreadable(data_dir);
    let mut list = load(data_dir);
    how(&mut list);
    let extra = list.len().saturating_sub(KEPT);
    list.drain(..extra);
    save(data_dir, &list)
}

/// The same for equal names: Windows does not tell large letters from small ones.
fn plain(path: &Path) -> String {
    path.to_string_lossy().trim_end_matches('\\').to_lowercase()
}

fn same(a: &Path, b: &Path) -> bool {
    plain(a) == plain(b)
}

pub(super) fn can_undo(data_dir: &Path, folder: &Path) -> bool {
    load(data_dir).iter().any(|tidied| same(&tidied.folder, folder))
}

/// The folder an environment variable names.
fn places(name: &str) -> impl Iterator<Item = PathBuf> {
    std::env::var_os(name)
        .map(PathBuf::from)
        .into_iter()
        .flat_map(spellings)
}

fn is(name: &str, folder: &Path) -> bool {
    places(name).any(|place| same(&place, folder))
}

fn is_below(name: &str, folder: &Path) -> bool {
    let folder = PathBuf::from(plain(folder));
    places(name).any(|place| folder.starts_with(plain(&place)))
}

/// Folders that must stay as they are: drives, those of Windows and of programs, the home of the user, projects.
fn must_stay(folder: &Path) -> bool {
    // By its real name too: a link may lead to it.
    stays(folder) || real_name(folder).is_some_and(|real| !same(&real, folder) && stays(&real))
}

fn stays(folder: &Path) -> bool {
    // What the user keeps in the folder for temporary files is theirs, though it lies below LOCALAPPDATA.
    let program = ["WINDIR", "ProgramFiles", "ProgramFiles(x86)", "ProgramData", "APPDATA"]
        .into_iter()
        .any(|name| is_below(name, folder))
        || is_below("LOCALAPPDATA", folder) && !is_below("TEMP", folder);
    // A folder inside a project belongs to it. What lies in the home of the user or on the drive itself says nothing about
    // the folders there.
    let mut around = folder.ancestors().take_while(|folder| !is_top(folder));
    folder.parent().is_none() || is("USERPROFILE", folder) || is("PUBLIC", folder) || program || around.any(is_project)
}

/// The home of the user, the folder for temporary files or a drive.
fn is_top(folder: &Path) -> bool {
    folder.parent().is_none() || is("USERPROFILE", folder) || is("TEMP", folder)
}

fn is_project(folder: &Path) -> bool {
    fs::read_dir(folder).is_ok_and(|dir| {
        dir.flatten().any(|entry| {
            let name = entry.file_name().to_string_lossy().to_lowercase();
            PROJECT.contains(&name.as_str()) || PROJECT_FILES.contains(&extension(Path::new(&name)).as_str())
        })
    })
}

/// Downloads, Desktop and the like, where anything comes together.
fn is_pile(folder: &Path) -> bool {
    folder
        .parent()
        .is_some_and(|above| is("USERPROFILE", above) || is("OneDrive", above))
}

/// The files of `folder` with where they would go, by folder.
fn plan(folder: &Path) -> Outcome<BTreeMap<Sort, Vec<PathBuf>>> {
    if must_stay(folder) {
        return Err(Trouble::new(Reason::Keep, folder.display()));
    }
    let mut files: Vec<(PathBuf, u64, u32)> = Vec::new();
    for entry in fs::read_dir(folder).map_err(Trouble::read(folder))? {
        let entry = entry.map_err(Trouble::read(folder))?;
        let Ok(meta) = entry.metadata() else { continue };
        let name = entry.file_name();
        // Hidden files, and those a program is still writing.
        let passing = name.to_string_lossy().starts_with(['~', '.'])
            || matches!(
                extension(Path::new(&name)).as_str(),
                "tmp" | "part" | "crdownload" | "download"
            );
        if meta.is_file() && meta.file_attributes() & HIDDEN_OR_SYSTEM == 0 && !passing {
            files.push((entry.path(), meta.len(), meta.file_attributes()));
        }
    }
    // A program that lies here with its parts would not run without them. In a folder of its own the pictures and sounds
    // are parts too.
    let has = |ext: &str| files.iter().any(|(path, ..)| extension(path) == ext);
    let runs_here = has("dll");
    if runs_here && has("exe") && !is_pile(folder) {
        return Err(Trouble::new(Reason::Keep, folder.display()));
    }
    // The shortest name is the original: copies are called "a (1)" or "a - Copy".
    files.sort_by(|a, b| (a.0.as_os_str().len(), &a.0).cmp(&(b.0.as_os_str().len(), &b.0)));
    let mut sizes: HashMap<u64, usize> = HashMap::new();
    for (_, bytes, _) in &files {
        *sizes.entry(*bytes).or_default() += 1;
    }
    // Files of different kinds with the same bytes, such as empty documents, are no copies of each other.
    let mut seen: HashSet<([u8; 32], String)> = HashSet::new();
    let mut plan: BTreeMap<Sort, Vec<PathBuf>> = BTreeMap::new();
    for (path, bytes, attributes) in files {
        let Some(mut sort) = Sort::of(&path) else { continue };
        if runs_here && sort == Sort::Programs {
            continue;
        }
        let here = attributes & ELSEWHERE == 0;
        if bytes > 0
            && here
            && sizes[&bytes] > 1
            && let Ok(hash) = hash(&path)
            && !seen.insert((hash, extension(&path)))
        {
            sort = Sort::Copies;
        }
        plan.entry(sort).or_default().push(path);
    }
    if plan.is_empty() {
        return Err(Reason::Empty.into());
    }
    for files in plan.values_mut() {
        files.sort_by_key(|path| path.to_string_lossy().to_lowercase());
    }
    Ok(plan)
}

fn hash(path: &Path) -> io::Result<[u8; 32]> {
    let mut file = File::open(path)?;
    let mut hasher = Sha256::new();
    let mut buffer = vec![0; 256 << 10];
    loop {
        match file.read(&mut buffer)? {
            0 => return Ok(hasher.finalize().into()),
            count => hasher.update(&buffer[..count]),
        }
    }
}

fn file_name(path: &Path) -> String {
    path.file_name().unwrap_or_default().to_string_lossy().into_owned()
}

pub(super) fn preview(folder: &Path, lang: Lang) -> Outcome<Vec<Group>> {
    Ok(plan(folder)?
        .into_iter()
        .map(|(sort, files)| Group {
            name: sort.name(lang),
            count: files.len(),
            some: files.iter().take(SOME).map(|path| file_name(path)).collect(),
        })
        .collect())
}

pub(super) fn tidy(folder: &Path, data_dir: &Path, lang: Lang, done: &mut dyn FnMut(f32)) -> Outcome<Saved> {
    let _alone = alone();
    let plan = plan(folder)?;
    let total: usize = plan.values().map(Vec::len).sum();
    let mut tidied = Tidied {
        folder: folder.to_owned(),
        moves: Vec::new(),
        made: Vec::new(),
    };
    let mut taken = HashSet::new();
    for (sort, files) in &plan {
        let name = PathBuf::from(sort.name(lang));
        if !folder.join(&name).exists() {
            tidied.made.push(name.clone());
        }
        for path in files {
            let file = file_name(path);
            let to = free_in(folder, &name, &file, &mut taken);
            tidied.moves.push((file.into(), to));
        }
    }
    // An earlier tidying of this folder stays undoable together with this one: its moves come first.
    change(data_dir, |list| {
        let earlier = list.iter().position(|t| same(&t.folder, folder));
        let mut both = earlier.map(|at| list.remove(at)).unwrap_or(Tidied {
            moves: Vec::new(),
            made: Vec::new(),
            ..tidied.clone()
        });
        both.moves.extend(tidied.moves.iter().cloned());
        both.made.extend(tidied.made.iter().cloned());
        list.push(both);
    })?;

    let mut moved = HashSet::new();
    let mut trouble = None;
    for name in &tidied.made {
        if let Err(e) = fs::create_dir_all(folder.join(name)) {
            trouble.get_or_insert(e);
        }
    }
    for (index, (from, to)) in tidied.moves.iter().enumerate() {
        // A file in use stays where it is.
        match rename_new(&folder.join(from), &folder.join(to)) {
            Ok(()) => {
                moved.insert(to);
            }
            Err(e) => {
                note(format!("not tidied: {}: {e}", folder.join(from).display()));
                trouble.get_or_insert(e);
            }
        }
        done((index + 1) as f32 / total as f32);
    }
    remove_empty(folder, &tidied.made);
    if moved.len() < total {
        let planned: HashSet<&PathBuf> = tidied.moves.iter().map(|(_, to)| to).collect();
        change(data_dir, |list| {
            if let Some(at) = list.iter().position(|t| same(&t.folder, folder)) {
                let entry = &mut list[at];
                entry
                    .moves
                    .retain(|(_, to)| moved.contains(to) || !planned.contains(to));
                if entry.moves.is_empty() {
                    list.remove(at);
                }
            }
        })?;
    }
    if moved.is_empty() {
        let why = trouble.map_or_else(String::new, |e| e.to_string());
        return Err(Trouble::new(Reason::Write, format!("no file could be moved: {why}")));
    }
    Ok(Saved {
        path: folder.to_owned(),
        count: moved.len(),
        before: 0,
        after: 0,
    })
}

/// `name/file`, with a number when that is taken there or by another move.
fn free_in(folder: &Path, name: &Path, file: &str, taken: &mut HashSet<String>) -> PathBuf {
    let whole = Path::new(file);
    let stem = whole.file_stem().unwrap_or_default().to_string_lossy().into_owned();
    let ext = whole
        .extension()
        .map(|e| format!(".{}", e.to_string_lossy()))
        .unwrap_or_default();
    let mut to = name.join(file);
    let mut number = 2;
    while folder.join(&to).exists() || !taken.insert(plain(&to)) {
        to = name.join(format!("{stem} ({number}){ext}"));
        number += 1;
    }
    to
}

fn remove_empty(folder: &Path, made: &[PathBuf]) {
    for name in made {
        // Refuses a folder with something in it.
        let _ = fs::remove_dir(folder.join(name));
    }
}

/// Puts the files back. What the user moved or renamed since then stays where it is.
pub(super) fn undo(folder: &Path, data_dir: &Path, done: &mut dyn FnMut(f32)) -> Outcome<Saved> {
    let _alone = alone();
    let tidied = (load(data_dir).into_iter())
        .find(|t| same(&t.folder, folder))
        .ok_or(Reason::Gone)?;
    let total = tidied.moves.len().max(1);
    let mut back = 0;
    let mut left = Vec::new();
    for (index, (from, to)) in tidied.moves.iter().enumerate().rev() {
        let now = folder.join(to);
        if now.exists() {
            let stem = from.file_stem().unwrap_or_default().to_string_lossy();
            let ext = from.extension().unwrap_or_default().to_string_lossy();
            match move_to_free(&now, folder, &stem, &ext) {
                Ok(_) => back += 1,
                Err(e) => {
                    note(format!("not put back: {}: {e}", now.display()));
                    left.push((from.clone(), to.clone()));
                }
            }
        }
        done((total - index) as f32 / total as f32);
    }
    remove_empty(folder, &tidied.made);
    left.reverse();
    let stuck = !left.is_empty();
    change(data_dir, |list| {
        list.retain(|t| !same(&t.folder, folder));
        if stuck {
            list.push(Tidied { moves: left, ..tidied });
        }
    })?;
    if back == 0 {
        return Err(if stuck { Reason::Write } else { Reason::Gone }.into());
    }
    Ok(Saved {
        path: folder.to_owned(),
        count: back,
        before: 0,
        after: 0,
    })
}

#[cfg(test)]
mod tests {
    use super::super::output::tests::Folder;
    use super::*;

    fn messy(name: &str) -> (Folder, PathBuf) {
        let folder = Folder::new(name);
        let dir = folder.0.join("Tải về");
        for (file, bytes) in [
            ("biển.jpg", "sea"),
            ("biển (1).jpg", "sea"),
            ("phim.mp4", "film"),
            ("giấy.pdf", "paper"),
            ("bài.mp3", "song"),
            ("bản ghi.txt", "song"),
            ("lạ.xyz", "odd"),
            ("đang tải.crdownload", "half"),
            ("Dự án/ảnh.jpg", "stays"),
        ] {
            folder.write(&format!("Tải về/{file}"), bytes.as_bytes());
        }
        (folder, dir)
    }

    fn all(dir: &Path) -> Vec<String> {
        let mut found = Vec::new();
        let mut open = vec![dir.to_owned()];
        while let Some(next) = open.pop() {
            for entry in fs::read_dir(next).unwrap().flatten() {
                if entry.path().is_dir() {
                    open.push(entry.path());
                }
                let name = entry
                    .path()
                    .strip_prefix(dir)
                    .unwrap()
                    .to_string_lossy()
                    .replace('\\', "/");
                found.push(name);
            }
        }
        found.sort();
        found
    }

    #[test]
    fn a_folder_is_sorted_and_put_back_exactly_as_it_was() {
        let (folder, dir) = messy("tidy");
        let before = all(&dir);
        let groups = preview(&dir, Lang::Vi).unwrap();
        assert_eq!(all(&dir), before, "a preview moves nothing");
        let counts: Vec<usize> = groups.iter().map(|g| g.count).collect();
        assert_eq!(counts, [1, 1, 1, 2, 1], "{groups:?}");
        let saved = tidy(&dir, &folder.0, Lang::Vi, &mut |_| {}).unwrap();
        assert_eq!(saved.count, 6);
        let copies = Sort::Copies.name(Lang::Vi);
        let now = all(&dir);
        assert!(now.contains(&format!("{copies}/biển (1).jpg")), "{now:?}");
        assert!(now.contains(&"lạ.xyz".to_owned()) && now.contains(&"đang tải.crdownload".to_owned()));
        assert!(now.contains(&"Dự án/ảnh.jpg".to_owned()));
        assert!(can_undo(&folder.0, &dir));
        assert_eq!(undo(&dir, &folder.0, &mut |_| {}).unwrap().count, 6);
        assert_eq!(all(&dir), before);
        assert!(!can_undo(&folder.0, &dir));
    }

    #[test]
    fn tidied_twice_is_undone_at_once_and_names_never_clash() {
        let (folder, dir) = messy("twice");
        tidy(&dir, &folder.0, Lang::En, &mut |_| {}).unwrap();
        folder.write("Tải về/biển.jpg", b"another sea");
        tidy(&dir, &folder.0, Lang::En, &mut |_| {}).unwrap();
        let pictures = Sort::Pictures.name(Lang::En);
        let now = all(&dir);
        assert!(now.contains(&format!("{pictures}/biển (2).jpg")), "{now:?}");
        undo(&dir, &folder.0, &mut |_| {}).unwrap();
        let back = all(&dir);
        assert!(!back.iter().any(|name| name.starts_with(&pictures)), "{back:?}");
        assert_eq!(
            back.iter().filter(|name| name.starts_with("biển")).count(),
            3,
            "{back:?}"
        );
    }

    #[test]
    fn folders_tidied_at_the_same_time_can_all_be_undone() {
        let all: Vec<(Folder, PathBuf)> = (0..6).map(|i| messy(&format!("at-once-{i}"))).collect();
        let data = Folder::new("at-once-data");
        let names = |dir: &Path| {
            let mut names: Vec<_> = fs::read_dir(dir).unwrap().map(|e| e.unwrap().file_name()).collect();
            names.sort();
            names
        };
        let before: Vec<_> = all.iter().map(|(_, dir)| names(dir)).collect();
        for undoes in [false, true] {
            std::thread::scope(|scope| {
                for (_, dir) in &all {
                    scope.spawn(|| {
                        if undoes {
                            undo(dir, &data.0, &mut |_| {}).unwrap();
                        } else {
                            tidy(dir, &data.0, Lang::Vi, &mut |_| {}).unwrap();
                        }
                    });
                }
            });
            assert!(all.iter().all(|(_, dir)| can_undo(&data.0, dir) != undoes));
        }
        let after: Vec<_> = all.iter().map(|(_, dir)| names(dir)).collect();
        assert_eq!(before, after);
    }

    #[test]
    fn a_folder_tidied_twice_at_once_can_be_undone() {
        let (folder, dir) = messy("twice-at-once");
        for i in 0..200 {
            fs::write(dir.join(format!("{i}.png")), i.to_string()).unwrap();
        }
        let count = || {
            fs::read_dir(&dir)
                .unwrap()
                .flatten()
                .filter(|e| e.path().is_file())
                .count()
        };
        let before = count();
        std::thread::scope(|scope| {
            for _ in 0..4 {
                scope.spawn(|| tidy(&dir, &folder.0, Lang::Vi, &mut |_| {}).map_err(|e| e.reason));
            }
        });
        assert!(count() < before);
        undo(&dir, &folder.0, &mut |_| {}).unwrap();
        assert_eq!(count(), before);
    }

    #[test]
    fn what_was_deleted_since_then_is_not_told_to_be_back() {
        let (folder, dir) = messy("deleted");
        tidy(&dir, &folder.0, Lang::Vi, &mut |_| {}).unwrap();
        for entry in fs::read_dir(&dir).unwrap().flatten().filter(|e| e.path().is_dir()) {
            fs::remove_dir_all(entry.path()).unwrap();
        }
        assert_eq!(undo(&dir, &folder.0, &mut |_| {}).unwrap_err().reason, Reason::Gone);
        assert!(!can_undo(&folder.0, &dir));
    }

    #[test]
    fn a_program_stays_with_its_parts() {
        let (_folder, dir) = messy("program");
        for name in ["tool.exe", "core.dll"] {
            fs::write(dir.join(name), name).unwrap();
        }
        assert_eq!(preview(&dir, Lang::Vi).unwrap_err().reason, Reason::Keep);
        let home = PathBuf::from(std::env::var_os("USERPROFILE").unwrap());
        assert!(is_pile(&home.join("Downloads")) && !is_pile(&home.join("Downloads").join("Game")));
        fs::remove_file(dir.join("tool.exe")).unwrap();
        assert!(preview(&dir, Lang::Vi).is_ok());
    }

    #[test]
    fn a_list_that_cannot_be_read_is_kept_aside() {
        let (folder, dir) = messy("unreadable");
        folder.write(FILE, b"[{");
        tidy(&dir, &folder.0, Lang::En, &mut |_| {}).unwrap();
        assert_eq!(fs::read(folder.0.join("tidied.unreadable.json")).unwrap(), b"[{");
        undo(&dir, &folder.0, &mut |_| {}).unwrap();
        assert!(dir.join("phim.mp4").exists());
    }

    #[test]
    fn projects_and_the_folders_of_windows_stay_as_they_are() {
        let folder = Folder::new("project");
        folder.write("app/package.json", b"{}");
        folder.write("app/logo.png", b"logo");
        assert_eq!(
            preview(&folder.0.join("app"), Lang::En).unwrap_err().reason,
            Reason::Keep
        );
        folder.write("app/assets/photos/a.png", b"a");
        assert!(must_stay(&folder.0.join("app/assets/photos")), "inside a project");
        let windows = PathBuf::from(std::env::var_os("WINDIR").unwrap());
        assert!(must_stay(&windows) && must_stay(&windows.join("System32")) && must_stay(Path::new("C:\\")));
        assert!(must_stay(&PathBuf::from(std::env::var_os("USERPROFILE").unwrap())));
        folder.write("empty/lạ.xyz", b"odd");
        assert_eq!(
            preview(&folder.0.join("empty"), Lang::En).unwrap_err().reason,
            Reason::Empty
        );
    }

    #[test]
    fn a_folder_is_known_by_its_real_name_too() {
        let folder = Folder::new("spelling");
        folder.write("inside/a.txt", b"a");
        let real = real_name(&folder.0).unwrap();
        let mut other = spellings(folder.0.join("inside").join(".."));
        assert!(!same(&other.next().unwrap(), &real));
        assert!(same(&other.next().unwrap(), &real));
        // However TEMP is written, what lies in it can be tidied.
        assert!(is_below("TEMP", &real) && !must_stay(&real));
        assert_eq!(spellings(folder.0.join("not there")).count(), 1);
    }

    #[test]
    fn what_the_user_moved_since_then_is_left_alone() {
        let (folder, dir) = messy("moved");
        tidy(&dir, &folder.0, Lang::En, &mut |_| {}).unwrap();
        let videos = Sort::Videos.name(Lang::En);
        fs::rename(
            dir.join(&videos).join("phim.mp4"),
            dir.join(&videos).join("phim hay.mp4"),
        )
        .unwrap();
        undo(&dir, &folder.0, &mut |_| {}).unwrap();
        let back = all(&dir);
        assert!(back.contains(&format!("{videos}/phim hay.mp4")), "{back:?}");
        assert!(back.contains(&"giấy.pdf".to_owned()));
    }
}
