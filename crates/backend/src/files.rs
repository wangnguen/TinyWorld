//! What a pet does with files dropped on it: smaller pictures and videos, zips, tidy folders and more.
//!
//! The work runs in a process of its own (`worker`), which the overlay starts when files are dropped (`Helper`) and which
//! ends with its job. Codecs, the model for backgrounds and pictures as large as they come thus never stay in the memory
//! of the overlay, and a broken file cannot take the pets down. Both sides talk in lines of JSON: the overlay sends a
//! `Start` and then an `Order`, the worker answers with `Told`. A worker whose input ends stops at once.
//!
//! The originals stay as they are: results are written beside them under a new name. Only `tidy` moves files, and it can
//! be undone.

mod blend;
mod cutout;
mod ending;
mod helper;
mod letters;
mod lines;
mod lock;
mod model;
mod output;
mod page;
mod parts;
mod pdf;
mod picture;
mod plane;
mod preview;
mod seven;
mod stamp;
mod text;
mod tidy;
mod unpack;
mod unzip;
mod video;
mod worker;
mod zip;

pub use helper::{Helper, reveal};
pub use video::{Clip, Smaller};
pub use worker::serve;

use crate::i18n::Lang;
use serde::{Deserialize, Serialize};
use std::fmt;
use std::io;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex, PoisonError};

/// The argument that makes this program a worker.
pub const FLAG: &str = "--files";
/// What Discord takes without Nitro (since August 2026), and what gets through as an email: Outlook.com takes 20 MB, Gmail
/// 25 MB of a mail in which attachments are a third larger.
pub const DISCORD_BYTES: u64 = 20_000_000;
pub const EMAIL_BYTES: u64 = 18_000_000;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum Kind {
    Picture,
    Video,
    Audio,
    Pdf,
    /// Can be unpacked.
    Archive,
    Folder,
    Other,
}

const PICTURES: [&str; 11] = [
    "jpg", "jpeg", "jfif", "png", "bmp", "webp", "heic", "heif", "avif", "tif", "tiff",
];
const VIDEOS: [&str; 10] = ["mp4", "mov", "m4v", "mkv", "avi", "wmv", "webm", "3gp", "mts", "m2ts"];
const SOUNDS: [&str; 8] = ["mp3", "wav", "m4a", "aac", "flac", "wma", "ogg", "opus"];

/// The extension of a file name in small letters.
fn extension(path: &Path) -> String {
    path.extension().unwrap_or_default().to_string_lossy().to_lowercase()
}

/// Goes by the name alone; the overlay asks this while files hover over a pet.
fn kind_of_name(path: &Path) -> Kind {
    match extension(path).as_str() {
        "pdf" => Kind::Pdf,
        "zip" | "7z" => Kind::Archive,
        ext if PICTURES.contains(&ext) => Kind::Picture,
        ext if VIDEOS.contains(&ext) => Kind::Video,
        ext if SOUNDS.contains(&ext) => Kind::Audio,
        _ => Kind::Other,
    }
}

pub fn kind_of(path: &Path) -> Kind {
    if path.is_dir() {
        Kind::Folder
    } else {
        kind_of_name(path)
    }
}

/// Asking the disk or a network about each of thousands of files would hold up the pets and whoever drags them.
const ASKED: usize = 64;

/// The kind all of `paths` have in common, otherwise `Other`.
pub fn common_kind(paths: &[PathBuf]) -> Kind {
    let (first, others) = paths.split_at(paths.len().min(ASKED));
    let mut kinds = (first.iter().map(|path| kind_of(path))).chain(others.iter().map(|path| kind_of_name(path)));
    let first = kinds.next().unwrap_or(Kind::Other);
    if kinds.all(|kind| kind == first) {
        first
    } else {
        Kind::Other
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum Job {
    /// The numbers of videos, to choose how to make them smaller.
    Sizes,
    /// A smaller picture or video.
    Shrink,
    /// A video that is a little smaller and as sharp as before, and one that is as small as it gets.
    Light,
    Least,
    /// Small enough for a size the user chose (`Order::bytes`).
    Fit,
    /// Smaller pictures, packed into one zip.
    ShrinkZip,
    /// Small enough for Discord or for an email.
    Discord,
    Email,
    /// Pictures to JPG, or to PNG when all of them are JPG already; sounds to MP3.
    Convert,
    /// A picture large enough to choose how `Rotate` turns it (`Order::turns`).
    Turns,
    Rotate,
    Cutout,
    /// The words of the user on a picture.
    Stamp,
    /// The words in a picture as a text file.
    Text,
    /// The sound of a video as MP3.
    Sound,
    /// Pictures from along a video, to choose what `Trim` keeps.
    Film,
    /// A part of a video (`Order::part`).
    Trim,
    /// Several PDFs as one.
    Join,
    Zip,
    /// Smaller than a zip, but Windows 10 does not open it by itself.
    Seven,
    /// A 7z that needs a password (`Order::secret`).
    Guard,
    /// What is in an archive, in a folder of its own.
    Unpack,
    /// What `Tidy` would do.
    Plan,
    Tidy,
    /// Puts everything back where it was before `Tidy`.
    Undo,
}

impl Job {
    /// The name of its texts in the language files.
    pub fn key(self) -> &'static str {
        match self {
            Self::Sizes => "sizes",
            Self::Shrink => "shrink",
            Self::Light => "light",
            Self::Least => "least",
            Self::Fit => "fit",
            Self::ShrinkZip => "shrinkZip",
            Self::Discord => "discord",
            Self::Email => "email",
            Self::Convert => "convert",
            Self::Turns => "turns",
            Self::Rotate => "rotate",
            Self::Cutout => "cutout",
            Self::Stamp => "stamp",
            Self::Text => "text",
            Self::Sound => "sound",
            Self::Film => "film",
            Self::Trim => "trim",
            Self::Join => "join",
            Self::Zip => "zip",
            Self::Seven => "seven",
            Self::Guard => "guard",
            Self::Unpack => "unpack",
            Self::Plan => "plan",
            Self::Tidy => "tidy",
            Self::Undo => "undo",
        }
    }

    /// The most bytes the result may have.
    pub fn limit(self) -> Option<u64> {
        match self {
            Self::Discord => Some(DISCORD_BYTES),
            Self::Email => Some(EMAIL_BYTES),
            _ => None,
        }
    }

    /// Stopping half-way would leave some files moved and others not.
    pub fn can_stop(self) -> bool {
        !matches!(self, Self::Tidy | Self::Undo)
    }
}

/// Files that were dropped together, with what can be known about them at once.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Dropped {
    pub paths: Vec<PathBuf>,
    pub kind: Kind,
    /// All of them are pictures in JPG, which `Convert` makes into PNG.
    pub to_png: bool,
    /// The folder was tidied before and can go back to how it was.
    undo: bool,
}

impl Dropped {
    pub fn new(paths: Vec<PathBuf>, data_dir: &Path) -> Self {
        let kind = common_kind(&paths);
        Self {
            to_png: kind == Kind::Picture && paths.iter().all(|path| is_jpg(path)),
            undo: kind == Kind::Folder && paths.len() == 1 && tidy::can_undo(data_dir, &paths[0]),
            kind,
            paths,
        }
    }

    /// What can be done with them, the most useful first.
    pub fn jobs(&self) -> Vec<Job> {
        let single = self.paths.len() == 1;
        match self.kind {
            Kind::Picture if single => vec![
                Job::Shrink,
                Job::Convert,
                Job::Cutout,
                Job::Text,
                Job::Turns,
                Job::Stamp,
                Job::Zip,
                Job::Guard,
            ],
            Kind::Picture => vec![
                Job::Shrink,
                Job::ShrinkZip,
                Job::Convert,
                Job::Zip,
                Job::Turns,
                Job::Stamp,
                Job::Cutout,
                Job::Text,
                Job::Guard,
            ],
            Kind::Video if single => vec![Job::Sizes, Job::Film, Job::Sound, Job::Zip, Job::Guard],
            Kind::Video => vec![Job::Sizes, Job::Sound, Job::Zip, Job::Guard],
            Kind::Audio if self.paths.iter().any(|path| extension(path) != "mp3") => {
                vec![Job::Convert, Job::Zip, Job::Guard]
            }
            Kind::Pdf if !single => vec![Job::Join, Job::Zip, Job::Guard],
            Kind::Archive => vec![Job::Unpack, Job::Zip],
            Kind::Folder if single && self.undo => vec![Job::Undo, Job::Plan, Job::Zip, Job::Seven, Job::Guard],
            Kind::Folder if single => vec![Job::Plan, Job::Zip, Job::Seven, Job::Guard],
            Kind::Folder | Kind::Other => vec![Job::Zip, Job::Seven, Job::Guard],
            // Packed already, or nearly so.
            Kind::Audio | Kind::Pdf => vec![Job::Zip, Job::Guard],
        }
    }

    /// The few that are at hand without looking through all of `jobs`; `true` when there are more.
    pub fn first_jobs(&self) -> (Vec<Job>, bool) {
        const MOST: usize = 4;
        let mut all = self.jobs();
        if all.len() <= MOST {
            return (all, false);
        }
        if self.kind != Kind::Picture {
            all.truncate(MOST - 1);
            return (all, true);
        }
        let third = if self.paths.len() == 1 {
            Job::Cutout
        } else {
            Job::ShrinkZip
        };
        (vec![Job::Shrink, third, Job::Convert], true)
    }
}

/// JPG by its name.
fn is_jpg(path: &Path) -> bool {
    matches!(extension(path).as_str(), "jpg" | "jpeg" | "jfif")
}

/// The first line the worker reads.
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Start {
    pub paths: Vec<PathBuf>,
    pub data_dir: PathBuf,
    pub lang: Lang,
    /// Pixels along the longer side of the small picture (`Told::Picture`).
    pub picture: u32,
    /// For `Job::Stamp`.
    pub stamp: String,
}

/// A password on its way to the worker. It never shows in a log.
#[derive(Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(transparent)]
pub struct Secret(String);

impl Secret {
    /// `None` without a letter in it.
    pub fn new(text: String) -> Option<Self> {
        (!text.is_empty()).then_some(Self(text))
    }

    fn text(&self) -> &str {
        &self.0
    }
}

impl fmt::Debug for Secret {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("Secret")
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Order {
    pub job: Job,
    /// What `Job::Trim` keeps, from and to (seconds).
    pub part: Option<(f64, f64)>,
    /// The most that `Job::Fit` may leave.
    pub bytes: Option<u64>,
    /// How `Job::Rotate` turns pictures: quarters to the right.
    pub turns: Option<u32>,
    /// What `Job::Cutout` keeps of `Told::Parts`: a bit for each of them.
    pub parts: Option<u32>,
    /// The password for `Job::Guard`, or of the archives for `Job::Unpack`.
    pub secret: Option<Secret>,
}

impl From<Job> for Order {
    fn from(job: Job) -> Self {
        Self {
            job,
            part: None,
            bytes: job.limit(),
            turns: None,
            parts: None,
            secret: None,
        }
    }
}

/// The name Windows has for `path`, without links and short names.
pub fn real_name(path: &Path) -> Option<PathBuf> {
    let real = std::fs::canonicalize(path).ok()?;
    Some(match real.to_string_lossy().strip_prefix(r"\\?\") {
        Some(short) if !short.starts_with("UNC") => PathBuf::from(short),
        _ => real,
    })
}

/// `path` as it is written and by its real name. Windows writes the folder for temporary files with a short name when that
/// of the user is long, such as `C:\Users\RUNNER~1`, while what is dropped comes with the long one.
pub fn spellings(path: PathBuf) -> impl Iterator<Item = PathBuf> {
    let real = real_name(&path);
    std::iter::once(path).chain(real)
}

/// A limit in the MB that apps tell theirs in: "25 MB", "8,5 MB".
pub fn megabytes(bytes: u64, lang: Lang) -> String {
    let tenths = (bytes as f64 / 100_000.0).round() as u64;
    let comma = if lang == Lang::Vi { ',' } else { '.' };
    match (tenths / 10, tenths % 10) {
        (whole, 0) => format!("{whole} MB"),
        (whole, tenth) => format!("{whole}{comma}{tenth} MB"),
    }
}

/// A small picture: BGRA with premultiplied alpha, as base64.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Frame {
    pub width: u32,
    pub height: u32,
    pub bgra: String,
}

/// What the dropped files are like.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Look {
    pub bytes: u64,
    pub files: usize,
}

/// Files that would go to the same folder.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Group {
    pub name: String,
    pub count: usize,
    /// A few of the names.
    pub some: Vec<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Saved {
    /// The result, or the first of them.
    pub path: PathBuf,
    /// How many files were made or moved.
    pub count: usize,
    pub before: u64,
    pub after: u64,
}

/// Which archive needs a password.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Ask {
    /// Its place in `Start::paths`.
    pub file: usize,
    /// How many others are still closed.
    pub more: usize,
    /// The last password was not right for it.
    pub wrong: bool,
}

/// Why a job did not work out. The pet tells it in the words of `files.failed`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum Reason {
    /// Could not read a file.
    Read,
    /// Not allowed to write beside it.
    Write,
    /// The disk is full.
    Full,
    /// Windows has no codec for it.
    Codec,
    /// The video has no sound.
    NoSound,
    /// The picture shows nothing that stands out.
    NoSubject,
    NoText,
    /// It could not be made smaller.
    Small,
    /// The video is too long to fit.
    Long,
    /// A folder that should stay as it is: of Windows, of a program, or a project.
    Keep,
    /// Nothing in the folder to sort.
    Empty,
    /// It has a password.
    Locked,
    /// It has several pages or moves, and the result would only hold the first picture.
    Pages,
    /// Only a part of the file is there, as after a download that broke off.
    Half,
    /// The path is longer than most of Windows can open.
    Deep,
    /// Nothing is in the archive.
    Hollow,
    /// The archive wants to write outside of its folder.
    Unsafe,
    /// The archive is packed in a way that is not known here.
    Method,
    /// What was tidied is not there any more.
    Gone,
    Unknown,
}

impl Reason {
    pub fn key(self) -> &'static str {
        match self {
            Self::Read => "read",
            Self::Write => "write",
            Self::Full => "full",
            Self::Codec => "codec",
            Self::NoSound => "noSound",
            Self::NoSubject => "noSubject",
            Self::NoText => "noText",
            Self::Small => "small",
            Self::Long => "long",
            Self::Keep => "keep",
            Self::Empty => "empty",
            Self::Locked => "locked",
            Self::Pages => "pages",
            Self::Half => "half",
            Self::Deep => "deep",
            Self::Hollow => "hollow",
            Self::Unsafe => "unsafe",
            Self::Method => "method",
            Self::Gone => "gone",
            Self::Unknown => "unknown",
        }
    }
}

/// A line from the worker.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum Told {
    Look(Look),
    /// The small picture Explorer shows for the first file.
    Picture(Frame),
    /// A file that only counts once the job is done, or a folder with some; whoever ends the worker early removes it.
    Writing(PathBuf),
    /// From 0 to 1.
    Done(f32),
    Plan(Vec<Group>),
    /// How long the video is (seconds), with pictures evenly spread over it.
    Film(f64, Vec<Frame>),
    /// The videos that can be read.
    Clips(Vec<Clip>),
    /// The first picture, for `Job::Turns`.
    Large(Frame),
    /// The separate things that `Job::Cutout` found, each alone in the same place. It waits for an order that says which of
    /// them to keep.
    Parts(Vec<Frame>),
    /// `Job::Unpack` needs a password and waits for an order that has it. One without a password leaves the file closed.
    Secret(Ask),
    Saved(Saved),
    Failed(Reason),
    /// For the log.
    Note(String),
}

/// Passing files and folders, known to both sides: whoever is left removes them. Those that got their name since then are
/// not there under this one any more.
#[derive(Clone, Default)]
struct Writing(Arc<Mutex<Vec<PathBuf>>>);

impl Writing {
    fn add(&self, path: PathBuf) {
        self.0.lock().unwrap_or_else(PoisonError::into_inner).push(path);
    }

    /// `false` when some are still in use or were there again.
    fn remove(&self) -> bool {
        let paths = self.0.lock().unwrap_or_else(PoisonError::into_inner);
        let mut clean = true;
        for path in paths.iter().filter(|path| path.exists()) {
            clean = false;
            let _ = if path.is_dir() {
                std::fs::remove_dir_all(path)
            } else {
                std::fs::remove_file(path)
            };
        }
        clean
    }
}

/// A reason with what went wrong for the log.
#[derive(Debug)]
pub(crate) struct Trouble {
    reason: Reason,
    detail: String,
}

type Outcome<T> = Result<T, Trouble>;

impl Trouble {
    fn new(reason: Reason, detail: impl fmt::Display) -> Self {
        Self {
            reason,
            detail: detail.to_string(),
        }
    }

    /// While reading `path`.
    fn read(path: &Path) -> impl Fn(io::Error) -> Self {
        move |e| Self::new(Reason::Read, format!("{}: {e}", path.display()))
    }
}

impl From<Reason> for Trouble {
    fn from(reason: Reason) -> Self {
        Self::new(reason, "")
    }
}

/// While writing.
impl From<io::Error> for Trouble {
    fn from(e: io::Error) -> Self {
        let reason = match e.kind() {
            io::ErrorKind::StorageFull | io::ErrorKind::QuotaExceeded | io::ErrorKind::FileTooLarge => Reason::Full,
            io::ErrorKind::PermissionDenied | io::ErrorKind::ReadOnlyFilesystem => Reason::Write,
            _ => Reason::Unknown,
        };
        Self::new(reason, e)
    }
}

impl From<windows::core::Error> for Trouble {
    fn from(e: windows::core::Error) -> Self {
        use windows::Win32::Foundation::{
            E_ACCESSDENIED, ERROR_DISK_FULL, WINCODEC_ERR_BADIMAGE, WINCODEC_ERR_COMPONENTNOTFOUND,
        };
        /// `MF_E_TOPO_CODEC_NOT_FOUND`: a HEIC or AVIF picture on a PC without the codec inside it.
        const NO_CODEC: windows::core::HRESULT = windows::core::HRESULT(0xC00D_5212_u32.cast_signed());
        /// `MF_E_INVALID_FILE_FORMAT`.
        const NO_FILE: windows::core::HRESULT = windows::core::HRESULT(0xC00D_36BE_u32.cast_signed());
        let reason = match e.code() {
            code if code == E_ACCESSDENIED => Reason::Write,
            code if code == ERROR_DISK_FULL.to_hresult() => Reason::Full,
            code if code == WINCODEC_ERR_COMPONENTNOTFOUND || code == NO_CODEC => Reason::Codec,
            code if code == WINCODEC_ERR_BADIMAGE || code == NO_FILE => Reason::Read,
            _ => Reason::Unknown,
        };
        Self::new(reason, e)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn files_are_told_apart_by_their_names() {
        for (name, kind) in [
            ("a.JPG", Kind::Picture),
            ("b.heic", Kind::Picture),
            ("clip.MOV", Kind::Video),
            ("song.flac", Kind::Audio),
            ("paper.pdf", Kind::Pdf),
            ("all.ZIP", Kind::Archive),
            ("all.7z", Kind::Archive),
            ("moving.gif", Kind::Other),
            ("noext", Kind::Other),
        ] {
            assert_eq!(kind_of_name(Path::new(name)), kind, "{name}");
        }
        let paths = |names: &[&str]| names.iter().map(PathBuf::from).collect::<Vec<_>>();
        assert_eq!(common_kind(&paths(&["a.png", "b.jpg"])), Kind::Picture);
        assert_eq!(common_kind(&paths(&["a.png", "b.pdf"])), Kind::Other);
        assert_eq!(
            common_kind(&std::iter::once(std::env::temp_dir()).collect::<Vec<_>>()),
            Kind::Folder
        );
    }

    #[test]
    fn every_kind_can_at_least_be_zipped() {
        let nowhere = Path::new("Z:/none");
        let jobs = |names: &[&str]| Dropped::new(names.iter().map(PathBuf::from).collect(), nowhere).jobs();
        for name in ["a.png", "a.mp4", "a.wav", "a.mp3", "a.pdf", "a.zip", "a.xyz"] {
            assert!(
                jobs(&[name]).contains(&Job::Zip) && jobs(&[name, name]).contains(&Job::Zip),
                "{name}"
            );
        }
        assert!(jobs(&["a.pdf", "b.pdf"]).contains(&Job::Join) && !jobs(&["a.pdf"]).contains(&Job::Join));
        assert!(!jobs(&["a.mp3"]).contains(&Job::Convert), "it is MP3 already");
        assert!(Dropped::new(vec!["a.jpg".into(), "b.JPEG".into()], nowhere).to_png);
        assert!(!Dropped::new(vec!["a.jpg".into(), "b.png".into()], nowhere).to_png);
    }

    #[test]
    fn a_few_jobs_come_first() {
        let first = |names: &[&str]| {
            let paths = names.iter().map(PathBuf::from).collect();
            Dropped::new(paths, Path::new("Z:/none")).first_jobs()
        };
        assert_eq!(first(&["a.pdf"]), (vec![Job::Zip, Job::Guard], false));
        assert_eq!(first(&["a.zip"]), (vec![Job::Unpack, Job::Zip], false));
        assert_eq!(first(&["a.txt"]), (vec![Job::Zip, Job::Seven, Job::Guard], false));
        assert_eq!(first(&["a.jpg"]), (vec![Job::Shrink, Job::Cutout, Job::Convert], true));
        assert_eq!(
            first(&["a.jpg", "b.jpg"]),
            (vec![Job::Shrink, Job::ShrinkZip, Job::Convert], true)
        );
        assert_eq!(first(&["a.mp4"]), (vec![Job::Sizes, Job::Film, Job::Sound], true));
        for names in [&["a.jpg"][..], &["a.jpg", "b.png"], &["a.mp4", "b.mp4"]] {
            let files = Dropped::new(names.iter().map(PathBuf::from).collect(), Path::new("Z:/none"));
            assert!(files.first_jobs().0.iter().all(|job| files.jobs().contains(job)));
        }
    }

    #[test]
    fn limits_read_like_those_of_apps() {
        assert_eq!(megabytes(DISCORD_BYTES, Lang::Vi), "20 MB");
        assert_eq!(megabytes(8_500_000, Lang::Vi), "8,5 MB");
        assert_eq!(megabytes(8_500_000, Lang::En), "8.5 MB");
    }

    #[test]
    fn a_password_reaches_the_worker_but_no_log() {
        let order = Order {
            secret: Secret::new("mở ra".into()),
            ..Job::Unpack.into()
        };
        assert!(!format!("{order:?}").contains("mở"));
        let line = serde_json::to_string(&order).unwrap();
        assert_eq!(serde_json::from_str::<Order>(&line).unwrap(), order);
        assert!(Secret::new(String::new()).is_none());
    }

    #[test]
    fn a_line_of_the_worker_survives_the_way_there_and_back() {
        let lines = [
            Told::Look(Look::default()),
            Told::Done(0.5),
            Told::Failed(Reason::NoSound),
            Told::Secret(Ask::default()),
            Told::Saved(Saved {
                path: "C:/a/Bánh.zip".into(),
                count: 1,
                before: 10,
                after: 5,
            }),
        ];
        for told in lines {
            let line = serde_json::to_string(&told).unwrap();
            assert!(!line.contains('\n'));
            assert_eq!(serde_json::from_str::<Told>(&line).unwrap(), told);
        }
    }
}
