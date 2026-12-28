//! The process that does the work (`FLAG`). It reads what to do from its input and answers on its output, a line of JSON
//! each (`Told`).

use super::cutout::Cut;
use super::ending::is_short;
use super::output::{is_deep, stem, was_full};
use super::picture::Pictures;
use super::{
    Ask, Clip, Frame, Job, Kind, Look, Order, Outcome, Reason, Saved, Secret, Start, Told, Trouble, Writing, extension,
    is_jpg, kind_of, megabytes, pdf, preview, seven, stamp, text, tidy, unpack, video, zip,
};
use std::io::{BufRead, Write};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{LazyLock, mpsc};
use std::time::{Duration, Instant};
use windows::Win32::System::Com::{COINIT_MULTITHREADED, CoInitializeEx};

/// The bar moves this often at most.
const PACE: Duration = Duration::from_millis(80);

/// A file that a codec still writes cannot be removed. A worker that has to stop waits this long for it.
const PATIENCE: Duration = Duration::from_secs(20);
/// A file whose name was told may only be made a moment later.
const MOMENT: Duration = Duration::from_millis(60);

/// What is being written, for a worker that has to stop.
static WRITING: LazyLock<Writing> = LazyLock::new(Writing::default);
/// The job at hand has to be finished even when nobody waits for it (`Job::can_stop`).
static MUST_FINISH: AtomicBool = AtomicBool::new(false);
/// Nobody wants the result any more.
static STOPPED: AtomicBool = AtomicBool::new(false);

pub(super) fn is_stopped() -> bool {
    STOPPED.load(Ordering::SeqCst)
}

/// Asked before each of several files.
fn go_on() -> Outcome<()> {
    if is_stopped() {
        return Err(Trouble::new(Reason::Unknown, "not wanted any more"));
    }
    Ok(())
}

pub(super) fn tell(told: &Told) {
    if let Told::Writing(path) = told {
        WRITING.add(path.clone());
    }
    if cfg!(test) {
        return;
    }
    let Ok(line) = serde_json::to_string(told) else { return };
    let mut out = std::io::stdout().lock();
    let _ = writeln!(out, "{line}").and_then(|()| out.flush());
}

/// Writes a line to the log, which is open in the overlay.
pub(super) fn note(text: String) {
    tell(&Told::Note(text));
}

/// Runs until a job is done or the input ends.
pub fn serve() {
    std::panic::set_hook(Box::new(|info| note(format!("panic: {info}"))));
    let mut first = String::new();
    if std::io::stdin().lock().read_line(&mut first).is_err() {
        return;
    }
    let Ok(start) = serde_json::from_str::<Start>(&first) else {
        return;
    };
    // SAFETY: gets this thread ready for COM; passes no pointers.
    let _ = unsafe { CoInitializeEx(None, COINIT_MULTITHREADED) };
    // Neither of these keeps a job waiting: a folder can hold any number of files.
    let paths = start.paths.clone();
    std::thread::spawn(move || {
        let (files, bytes) = zip::measure(&paths);
        tell(&Told::Look(Look { bytes, files }));
    });
    if let Some(path) = start.paths.first().cloned() {
        let side = start.picture;
        std::thread::spawn(move || {
            if let Some(picture) = preview::picture(&path, side) {
                tell(&Told::Picture(picture));
            }
        });
    }
    let (tx, orders) = mpsc::channel();
    std::thread::spawn(move || {
        for line in std::io::stdin().lock().lines().map_while(Result::ok) {
            match serde_json::from_str::<Order>(&line) {
                Ok(order) => {
                    if tx.send(order).is_err() {
                        return;
                    }
                }
                Err(e) => {
                    // Whoever sent it waits for an answer.
                    note(format!("no order: {e}"));
                    tell(&Told::Failed(Reason::Unknown));
                    break;
                }
            }
        }
        // The overlay is gone or does not want the job any more.
        if !MUST_FINISH.load(Ordering::SeqCst) {
            STOPPED.store(true, Ordering::SeqCst);
            let since = Instant::now();
            WRITING.remove();
            loop {
                std::thread::sleep(MOMENT);
                if WRITING.remove() || since.elapsed() >= PATIENCE {
                    break;
                }
            }
            std::process::exit(1);
        }
    });
    let mut cut = None;
    let mut archives = None;
    for order in orders {
        let job = order.job;
        MUST_FINISH.store(!job.can_stop(), Ordering::SeqCst);
        let mut last = Instant::now();
        let mut done = |part: f32| {
            if last.elapsed() >= PACE {
                last = Instant::now();
                tell(&Told::Done(part.clamp(0.0, 1.0)));
            }
        };
        let result = match job {
            Job::Film | Job::Sizes | Job::Turns if start.paths.iter().all(|path| is_deep(path, "")) => {
                Err(Reason::Deep.into())
            }
            Job::Plan => tidy::preview(&start.paths[0], start.lang).map(Told::Plan),
            Job::Film => video::film(&start.paths[0], start.picture).map(|(seconds, film)| Told::Film(seconds, film)),
            Job::Sizes => clips(&start.paths).map(Told::Clips),
            Job::Turns => large(&start).map(Told::Large),
            Job::Cutout if order.parts.is_none() && start.paths.len() == 1 => {
                parts(&start, &mut cut).and_then(|parts| match parts.len() {
                    0 | 1 => run(&start, &order, &mut cut, &mut done).map(Told::Saved),
                    _ => Ok(Told::Parts(parts)),
                })
            }
            Job::Unpack => {
                (archives.get_or_insert_with(|| Archives::new(&start.paths))).open(order.secret.as_ref(), &mut done)
            }
            _ => run(&start, &order, &mut cut, &mut done).map(Told::Saved),
        };
        let told = result.unwrap_or_else(|e| {
            note(format!("{job:?}: {:?} {}", e.reason, e.detail));
            Told::Failed(match e.reason {
                Reason::Read | Reason::Write | Reason::Codec | Reason::Unknown if was_full() => Reason::Full,
                Reason::Read | Reason::Codec | Reason::Unknown if start.paths.iter().any(|path| is_short(path)) => {
                    Reason::Half
                }
                reason => reason,
            })
        });
        tell(&told);
        if matches!(told, Told::Saved(_) | Told::Failed(_)) {
            return;
        }
    }
}

/// Adds up what happens to each of several files. One that fails does not keep the others from being done; its reason is
/// told when none works out. `called` is the name its result gets. One that can stay as it is stands for its own result.
fn each(
    paths: &[PathBuf],
    called: &dyn Fn(&Path) -> String,
    done: &mut dyn FnMut(f32),
    mut one: impl FnMut(&Path, &mut dyn FnMut(f32)) -> Outcome<(PathBuf, u64)>,
) -> Outcome<Saved> {
    let mut saved: Option<Saved> = None;
    let mut trouble = None;
    for (index, path) in paths.iter().enumerate() {
        go_on()?;
        let mut part = |part: f32| done((index as f32 + part) / paths.len() as f32);
        let before = std::fs::metadata(path).map_or(0, |m| m.len());
        let made = if is_deep(path, &called(path)) {
            Err(Trouble::new(Reason::Deep, path.display()))
        } else {
            one(path, &mut part)
        };
        match made {
            Ok((made, after)) => {
                let saved = saved.get_or_insert_with(|| Saved {
                    path: made.clone(),
                    count: 0,
                    before: 0,
                    after: 0,
                });
                // The user wants to see what is new.
                if paths.contains(&saved.path) {
                    saved.path = made;
                }
                saved.count += 1;
                saved.before += before;
                saved.after += after;
            }
            Err(e) => {
                note(format!("{:?} {}", e.reason, e.detail));
                trouble.get_or_insert(e);
            }
        }
        part(1.0);
    }
    match (saved, trouble) {
        // Those that could stay as they are do not make up for it when nothing new came of the others.
        (Some(saved), Some(trouble)) if paths.contains(&saved.path) => Err(trouble),
        (Some(saved), _) => Ok(saved),
        (None, trouble) => Err(trouble.unwrap_or(Reason::Read.into())),
    }
}

/// Archives that are unpacked together. Each can have a password of its own, so it is asked for one after the other.
struct Archives {
    paths: Vec<PathBuf>,
    /// Those that still need one (places in `paths`). The user is asked about the first.
    closed: Vec<usize>,
    asked: bool,
    skipped: bool,
    saved: Option<Saved>,
    trouble: Option<Trouble>,
}

impl Archives {
    fn new(paths: &[PathBuf]) -> Self {
        Self {
            paths: paths.to_vec(),
            closed: (0..paths.len()).collect(),
            asked: false,
            skipped: false,
            saved: None,
            trouble: None,
        }
    }

    /// First opens what needs no password. After that `secret` is for the archive that was asked about, and is tried on
    /// the rest once it fits; without one that archive stays closed. `Told::Secret` asks about the next.
    fn open(&mut self, secret: Option<&Secret>, done: &mut dyn FnMut(f32)) -> Outcome<Told> {
        let first = self.closed.first().copied().filter(|_| self.asked);
        if first.is_some() && secret.is_none() {
            self.closed.remove(0);
            self.skipped = true;
        } else {
            let mut left = std::mem::take(&mut self.closed).into_iter();
            let all = left.len();
            while let Some(file) = left.next() {
                go_on()?;
                let at = all - left.len() - 1;
                let mut part = |part: f32| done((at as f32 + part) / all as f32);
                if !self.open_one(file, secret, &mut part) {
                    self.closed.push(file);
                    if first == Some(file) {
                        self.closed.extend(left);
                        break;
                    }
                }
                part(1.0);
            }
        }
        if let Some(&file) = self.closed.first() {
            self.asked = true;
            return Ok(Told::Secret(Ask {
                file,
                more: self.closed.len() - 1,
                wrong: secret.is_some() && first == Some(file),
            }));
        }
        match (self.saved.take(), self.trouble.take()) {
            (Some(saved), _) => Ok(Told::Saved(saved)),
            (None, Some(trouble)) => Err(trouble),
            (None, None) if self.skipped => Err(Reason::Locked.into()),
            (None, None) => Err(Reason::Read.into()),
        }
    }

    /// `false` when it needs another password. Like in `each` one that fails does not keep the others back.
    fn open_one(&mut self, file: usize, secret: Option<&Secret>, done: &mut dyn FnMut(f32)) -> bool {
        let path = &self.paths[file];
        let made = if is_deep(path, &stem(path)) {
            Err(Trouble::new(Reason::Deep, path.display()))
        } else {
            unpack::unpack(path, secret, done)
        };
        match made {
            Ok((made, after)) => {
                let saved = self.saved.get_or_insert(Saved {
                    path: made,
                    count: 0,
                    before: 0,
                    after: 0,
                });
                saved.count += 1;
                saved.before += std::fs::metadata(path).map_or(0, |m| m.len());
                saved.after += after;
            }
            Err(e) if e.reason == Reason::Locked => return false,
            Err(e) => {
                note(format!("{:?} {}", e.reason, e.detail));
                self.trouble.get_or_insert(e);
            }
        }
        true
    }
}

/// One that cannot be read does not keep the others back.
fn clips(paths: &[PathBuf]) -> Outcome<Vec<Clip>> {
    let mut trouble = None;
    let mut clips = Vec::with_capacity(paths.len());
    for path in paths {
        match video::clip(path) {
            Ok(clip) => clips.push(clip),
            Err(e) => {
                trouble.get_or_insert(e);
            }
        }
    }
    match trouble {
        Some(trouble) if clips.is_empty() => Err(trouble),
        _ => Ok(clips),
    }
}

/// How many times as large as the small picture the one to turn is.
const LARGER: u32 = 3;

/// The first picture that opens, to see which way it stands.
fn large(start: &Start) -> Outcome<Frame> {
    let pictures = Pictures::new()?;
    let mut trouble = None;
    for path in &start.paths {
        match pictures.small(path, start.picture * LARGER) {
            Ok(frame) => return Ok(frame),
            Err(e) => {
                trouble.get_or_insert(e);
            }
        }
    }
    Err(trouble.unwrap_or(Reason::Read.into()))
}

/// The separate things in the picture. What was found is kept in `cut` until it is known which of them stay.
fn parts(start: &Start, cut: &mut Option<Cut>) -> Outcome<Vec<Frame>> {
    let path = &start.paths[0];
    if is_deep(path, "") {
        return Err(Reason::Deep.into());
    }
    let found = cut.insert(Cut::of(&Pictures::new()?, path)?);
    Ok(found.parts(start.picture * LARGER))
}

/// `cut`: what is known already of a picture whose background goes.
fn run(start: &Start, order: &Order, cut: &mut Option<Cut>, done: &mut dyn FnMut(f32)) -> Outcome<Saved> {
    let Order { job, part, .. } = *order;
    let bytes = order.bytes.or(job.limit());
    let same = |path: &Path| {
        Ok((
            path.to_owned(),
            std::fs::metadata(path).map_err(Trouble::read(path))?.len(),
        ))
    };
    let paths = &start.paths[..];
    let first = paths.first().ok_or(Reason::Read)?;
    // "Clip (small)": says what was done to the file.
    let called = |path: &Path| {
        let what = match bytes {
            Some(bytes) if job == Job::Fit => megabytes(bytes, start.lang),
            _ => start.lang.t(&format!("files.names.{}", job.key())),
        };
        format!("{} ({what})", stem(path))
    };
    match job {
        Job::Fit if bytes.is_none() => Err(Reason::Unknown.into()),
        Job::Light | Job::Shrink | Job::Least | Job::Discord | Job::Email | Job::Fit
            if kind_of(first) == Kind::Video =>
        {
            each(paths, &called, done, |path, done| {
                // Among several some may fit already.
                match bytes {
                    Some(limit) if paths.len() > 1 && video::clip(path)?.bytes <= limit => same(path),
                    _ => video::shrink(path, &called(path), job, bytes, done),
                }
            })
        }
        Job::Sound => each(paths, &stem, done, |path, done| video::sound(path, &stem(path), done)),
        // Among several formats some are what they should become.
        Job::Convert if kind_of(first) == Kind::Audio => each(paths, &stem, done, |path, done| {
            if extension(path) == "mp3" {
                same(path)
            } else {
                video::sound(path, &stem(path), done)
            }
        }),
        Job::Shrink => {
            let pictures = Pictures::new()?;
            each(paths, &called, done, |path, _| {
                pictures.shrink(path, super::output::beside(path), &called(path))
            })
        }
        Job::ShrinkZip => shrink_zip(paths, &called(first), done),
        Job::Convert => {
            let pictures = Pictures::new()?;
            let to_png = paths.iter().all(|path| is_jpg(path));
            each(paths, &stem, done, |path, _| {
                if !to_png && is_jpg(path) {
                    same(path)
                } else {
                    pictures.convert(path, to_png)
                }
            })
        }
        Job::Rotate => {
            let pictures = Pictures::new()?;
            let turns = order.turns.filter(|turns| turns % 4 > 0).ok_or(Reason::Unknown)?;
            each(paths, &called, done, |path, _| {
                pictures.rotate(path, turns, &called(path))
            })
        }
        Job::Cutout => {
            let pictures = Pictures::new()?;
            let keep = order.parts.unwrap_or(u32::MAX);
            each(paths, &called, done, |path, _| {
                let cut = cut.take().map_or_else(|| Cut::of(&pictures, path), Ok)?;
                cut.save(&pictures, path, &called(path), keep)
            })
        }
        Job::Stamp => {
            let pictures = Pictures::new()?;
            each(paths, &called, done, |path, _| {
                stamp::stamp(&pictures, path, &start.stamp, &called(path))
            })
        }
        Job::Trim => {
            let part = part.ok_or(Reason::Unknown)?;
            each(&paths[..1], &called, done, |path, done| {
                video::trim(path, &called(path), part, done)
            })
        }
        Job::Text => each(paths, &stem, done, |path, _| text::read(path)),
        Job::Join => pdf::join(paths, &called(first), done),
        Job::Zip => zip::pack(paths, done),
        Job::Seven => seven::pack(paths, None, done),
        Job::Guard => seven::pack(paths, Some(order.secret.as_ref().ok_or(Reason::Unknown)?), done),
        Job::Tidy => tidy::tidy(first, &start.data_dir, start.lang, done),
        Job::Undo => tidy::undo(first, &start.data_dir, done),
        // Those that only look and `Archives` are not done here, and the others are for videos.
        Job::Plan
        | Job::Unpack
        | Job::Film
        | Job::Sizes
        | Job::Turns
        | Job::Light
        | Job::Least
        | Job::Discord
        | Job::Email
        | Job::Fit => Err(Reason::Unknown.into()),
    }
}

/// Makes the pictures smaller in a passing folder and packs that; one that cannot get smaller or be read goes in as it is.
fn shrink_zip(paths: &[PathBuf], name: &str, done: &mut dyn FnMut(f32)) -> Outcome<Saved> {
    struct Passing(PathBuf);
    impl Drop for Passing {
        fn drop(&mut self) {
            let _ = std::fs::remove_dir_all(&self.0);
        }
    }
    let folder = Passing(std::env::temp_dir().join(format!("tinyworld-{}", std::process::id())));
    tell(&Told::Writing(folder.0.clone()));
    std::fs::create_dir_all(&folder.0)?;
    let pictures = Pictures::new()?;
    let mut small = Vec::new();
    let mut before = 0;
    for (index, path) in paths.iter().enumerate() {
        go_on()?;
        before += std::fs::metadata(path).map_err(Trouble::read(path))?.len();
        small.push(match pictures.shrink(path, &folder.0, &stem(path)) {
            Ok((made, _)) => made,
            Err(e) => {
                note(format!("packed as it is: {:?} {}", e.reason, e.detail));
                path.clone()
            }
        });
        done(0.95 * (index + 1) as f32 / paths.len() as f32);
    }
    let packed = zip::pack_as(&small, super::output::beside(&paths[0]), name, &mut |_| {})?;
    Ok(Saved { before, ..packed })
}

#[cfg(test)]
mod tests {
    use super::super::output::tests::Folder;
    use super::*;

    #[test]
    fn each_archive_can_have_a_password_of_its_own() {
        let folder = Folder::new("worker-archives");
        let secret = |text: &str| Secret::new(text.into());
        let packed = |name: &str, password: Option<Secret>| {
            let path = folder.write(&format!("{name}.txt"), name.as_bytes());
            let saved = seven::pack(std::slice::from_ref(&path), password.as_ref(), &mut |_| {}).unwrap();
            std::fs::remove_file(path).unwrap();
            saved.path
        };
        let broken = folder.write("broken.zip", b"no zip");
        let paths = [
            packed("a", None),
            packed("b", secret("1")),
            packed("c", secret("2")),
            packed("d", secret("3")),
            packed("e", secret("1")),
            broken,
        ];
        let mut archives = Archives::new(&paths);
        let mut open = |password: &str| archives.open(secret(password).as_ref(), &mut |_| {}).unwrap();

        let ask = |file, more, wrong| Told::Secret(Ask { file, more, wrong });

        assert_eq!(open(""), ask(1, 3, false));
        assert!(folder.0.join("a").is_dir(), "it needs no password");
        assert_eq!(open("2"), ask(1, 3, true), "only right for another one");
        assert_eq!(open("1"), ask(2, 1, false), "opens the last one too");
        assert_eq!(open("wrong"), ask(2, 1, true));
        assert_eq!(open(""), ask(3, 0, false), "without a password it is skipped");
        let Told::Saved(saved) = open("3") else { panic!() };
        assert_eq!((saved.count, saved.path), (4, folder.0.join("a")));
        assert_eq!(std::fs::read(folder.0.join("d/d.txt")).unwrap(), b"d");
        assert!(folder.0.join("e").is_dir() && !folder.0.join("c").exists());

        let mut archives = Archives::new(&paths[2..3]);
        let mut open = |password: &str| archives.open(secret(password).as_ref(), &mut |_| {});
        assert_eq!(open("").unwrap(), ask(0, 0, false));
        assert_eq!(open("").unwrap_err().reason, Reason::Locked, "nothing was opened");
    }
}
