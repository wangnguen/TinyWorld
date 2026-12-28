//! 7z archives. Files that are alike share what they have in common there, which a zip cannot do: source code gets a third
//! smaller than in a zip, while pictures and videos hardly change.

use super::output::{Output, beside, stem};
use super::unpack::{Item, Target, wrong};
use super::zip::{self, Entry};
use super::{Outcome, Reason, Saved, Secret, Trouble, extension, worker};
use sevenz_rust2::encoder_options::{AesEncoderOptions, Lzma2Options};
use sevenz_rust2::{Archive, ArchiveEntry, ArchiveReader, ArchiveWriter, Error, NtTime, Password, SourceReader};
use std::cell::RefCell;
use std::fs::{self, File};
use std::io::{self, BufReader, BufWriter, Read, Write};
use std::path::{Path, PathBuf};

/// An archive may ask for this much memory to be unpacked (KB). The largest setting of 7-Zip needs a quarter of it.
const MEMORY_KB: usize = 1 << 20;
/// How far back the packer looks for what is alike. It takes about eleven times as much memory.
const LOOK_BACK: u64 = 16 << 20;
const LEVEL: u32 = 6;

fn open(path: &Path, secret: Option<&Secret>) -> Outcome<ArchiveReader<BufReader<File>>> {
    let mut file = File::open(path).map_err(Trouble::read(path))?;
    if is_cut_off(&mut file).map_err(Trouble::read(path))? {
        return Err(Trouble::new(Reason::Half, format!("{}: cut off", path.display())));
    }
    let file = BufReader::with_capacity(256 << 10, file);
    let password = secret.map_or_else(Password::empty, |secret| Password::new(secret.text()));
    ArchiveReader::new_with_memory_limit(file, password, MEMORY_KB).map_err(reading)
}

/// The names in an archive may be readable while what is in the files is not.
fn has_locked_files(archive: &Archive) -> bool {
    (0..archive.files.len()).any(|index| archive.is_file_encrypted(index))
}

pub(super) fn is_locked(path: &Path) -> bool {
    match open(path, None) {
        Ok(reader) => has_locked_files(reader.archive()),
        Err(e) => e.reason == Reason::Locked,
    }
}

pub(super) fn unpack(path: &Path, secret: Option<&Secret>, done: &mut dyn FnMut(f32)) -> Outcome<(PathBuf, u64)> {
    let mut reader = open(path, secret)?;
    let archive = reader.archive();
    let locked = has_locked_files(archive);
    if locked && secret.is_none() {
        return Err(Reason::Locked.into());
    }
    let items: Vec<Item> = (archive.files.iter())
        .map(|entry| Item {
            name: entry.name.clone(),
            folder: entry.is_directory,
            bytes: entry.size,
        })
        .collect();
    // Block after block, and those without anything in them at the end.
    let mut order: Vec<usize> = (0..items.len()).collect();
    order.sort_by_key(|&index| {
        let block = archive.stream_map.file_block_index.get(index).copied().flatten();
        block.unwrap_or(usize::MAX)
    });
    let mut order = order.into_iter();
    let mut target = Target::new(path, &items)?;
    let mut trouble = None;
    let run = reader.for_each_entries(|entry, from| {
        let mut one = || {
            let index = order.next().filter(|&index| items[index].name == entry.name);
            let index = index.ok_or_else(|| wrong(&entry.name, "is not where the list says"))?;
            if entry.is_directory {
                return target.folder(index);
            }
            let modified = entry.has_last_modified_date.then(|| entry.last_modified_date.into());
            target.file(index, &items[index], modified, from, done)
        };
        one().map(|()| true).map_err(|e| {
            trouble = Some(e);
            Error::Other("stopped".into())
        })
    });
    let trouble = match (trouble, run) {
        (None, Ok(())) => return target.keep(),
        (Some(trouble), _) => trouble,
        (None, Err(e)) => reading(e),
    };
    Err(match trouble.reason {
        // The wrong password turns the files into noise.
        Reason::Read if locked => Trouble::new(Reason::Locked, trouble.detail),
        _ => trouble,
    })
}

/// The list stands at the end, and the start tells where. After a download that broke off it is not there.
fn is_cut_off(file: &mut File) -> io::Result<bool> {
    use std::io::Seek;
    let mut head = [0; 32];
    let whole = file.read_exact(&mut head).is_ok();
    let number = |at: usize| u64::from_le_bytes(std::array::from_fn(|i| head[at + i]));
    let end = number(12).saturating_add(number(20)).saturating_add(head.len() as u64);
    let length = file.metadata()?.len();
    file.rewind()?;
    Ok(whole && head.starts_with(b"7z\xbc\xaf\x27\x1c") && end > length)
}

/// What goes wrong while an archive is read.
fn reading(e: Error) -> Trouble {
    let reason = match &e {
        Error::PasswordRequired | Error::MaybeBadPassword(_) => Reason::Locked,
        Error::UnsupportedCompressionMethod(method) if method.contains("AES") => Reason::Locked,
        Error::UnsupportedCompressionMethod(_)
        | Error::UnsupportedVersion { .. }
        | Error::Unsupported(_)
        | Error::ExternalUnsupported
        | Error::MaxMemLimited { .. } => Reason::Method,
        _ => Reason::Read,
    };
    Trouble::new(reason, e)
}

/// A file that is only opened when its turn comes: there can be thousands.
struct Lazy<'a, 'b> {
    entry: &'a Entry,
    file: Option<File>,
    told: &'a RefCell<Told<'b>>,
}

/// What the files tell while they are packed.
struct Told<'a> {
    read: u64,
    total: u64,
    done: &'a mut dyn FnMut(f32),
    trouble: Option<Trouble>,
}

impl Read for Lazy<'_, '_> {
    fn read(&mut self, buffer: &mut [u8]) -> io::Result<usize> {
        let mut told = self.told.borrow_mut();
        if worker::is_stopped() {
            told.trouble = Some(Trouble::new(Reason::Unknown, "not wanted any more"));
            return Err(io::ErrorKind::Other.into());
        }
        let file = match &mut self.file {
            Some(file) => Ok(file),
            None => File::open(&self.entry.path).map(|file| self.file.insert(file)),
        };
        let count = file.and_then(|file| file.read(buffer)).map_err(|e| {
            told.trouble = Some(Trouble::new(
                Reason::Read,
                format!("{}: {e}", self.entry.path.display()),
            ));
            io::Error::from(io::ErrorKind::Other)
        })?;
        if count == 0 {
            self.file = None;
        }
        told.read += count as u64;
        let part = told.read as f64 / told.total.max(1) as f64;
        (told.done)(part as f32);
        Ok(count)
    }
}

/// Packs `paths` into one 7z beside the first of them. With a `secret` even the names in it are hidden.
pub(super) fn pack(paths: &[PathBuf], secret: Option<&Secret>, done: &mut dyn FnMut(f32)) -> Outcome<Saved> {
    let first = paths.first().ok_or(Reason::Read)?;
    let mut entries = zip::gather(paths)?;
    // What is alike stands together.
    entries.sort_by_cached_key(|entry| (extension(&entry.path), entry.name.to_lowercase()));
    let total: u64 = entries.iter().map(|entry| entry.bytes).sum();
    let out = Output::new(beside(first), &stem(first), "7z");
    let told = RefCell::new(Told {
        read: 0,
        total,
        done,
        trouble: None,
    });
    let packed = write(&entries, &out.path, total, secret, &told);
    if let Some(trouble) = told.into_inner().trouble {
        return Err(trouble);
    }
    packed.map_err(|e| match e {
        Error::Io(e, _) => e.into(),
        e => Trouble::new(Reason::Unknown, e),
    })?;
    let after = out.bytes();
    Ok(Saved {
        path: out.keep()?,
        count: entries.iter().filter(|entry| !entry.folder).count(),
        before: total,
        after,
    })
}

fn write(entries: &[Entry], to: &Path, total: u64, secret: Option<&Secret>, told: &RefCell<Told>) -> Result<(), Error> {
    let mut writer = ArchiveWriter::new(BufWriter::with_capacity(1 << 20, File::create(to)?))?;
    let mut options = Lzma2Options::from_level(LEVEL);
    options.set_dictionary_size(total.clamp(1 << 16, LOOK_BACK) as u32);
    let lock = secret.map(|secret| AesEncoderOptions::new(Password::new(secret.text())).into());
    writer.set_content_methods(lock.into_iter().chain([options.into()]).collect());
    let (mut listed, mut files) = (Vec::new(), Vec::new());
    for entry in entries {
        let mut item = if entry.folder {
            ArchiveEntry::new_directory(entry.name.trim_end_matches('/'))
        } else {
            ArchiveEntry::new_file(&entry.name)
        };
        item.has_stream = entry.bytes > 0;
        let modified = fs::metadata(&entry.path).and_then(|meta| meta.modified());
        if let Some(modified) = modified.ok().and_then(|time| NtTime::try_from(time).ok()) {
            item.last_modified_date = modified;
            item.has_last_modified_date = true;
        }
        if entry.bytes == 0 {
            writer.push_archive_entry::<&[u8]>(item, None)?;
            continue;
        }
        listed.push(item);
        files.push(SourceReader::new(Lazy {
            entry,
            file: None,
            told,
        }));
    }
    if !listed.is_empty() {
        writer.push_archive_entries(listed, files)?;
    }
    writer.finish()?.flush()?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::super::output::tests::Folder;
    use super::*;

    fn packed(folder: &Folder, name: &str) -> PathBuf {
        pack(&[folder.0.join(name)], None, &mut |_| {}).unwrap().path
    }

    #[test]
    fn what_was_packed_comes_out_again() {
        let folder = Folder::new("seven");
        folder.write("Ảnh/một.txt", &b"abc ".repeat(200_000));
        folder.write("Ảnh/sâu/hai.jpg", b"not really a picture");
        folder.write("Ảnh/rỗng.txt", b"");
        fs::create_dir_all(folder.0.join("Ảnh/trống")).unwrap();
        let mut last = 0.0;
        let saved = pack(&[folder.0.join("Ảnh")], None, &mut |done| last = done).unwrap();
        assert_eq!((saved.count, saved.before, last), (3, 800_020, 1.0));
        assert_eq!(saved.path, folder.0.join("Ảnh.7z"));
        assert!(saved.after < 1000, "{}", saved.after);

        last = 0.0;
        let (made, bytes) = unpack(&saved.path, None, &mut |done| last = done).unwrap();
        assert_eq!(made, folder.0.join("Ảnh (2)"));
        assert_eq!((bytes, last), (800_020, 1.0));
        assert_eq!(fs::read(made.join("một.txt")).unwrap(), b"abc ".repeat(200_000));
        assert_eq!(fs::read(made.join("sâu/hai.jpg")).unwrap(), b"not really a picture");
        assert_eq!(fs::read(made.join("rỗng.txt")).unwrap(), b"");
        assert!(made.join("trống").is_dir());
        let changed = |name: &str| fs::metadata(folder.0.join(name)).unwrap().modified().unwrap();
        assert_eq!(changed("Ảnh/một.txt"), changed("Ảnh (2)/một.txt"));
        assert_eq!(folder.names(), ["Ảnh", "Ảnh (2)", "Ảnh.7z"]);
    }

    #[test]
    fn files_that_are_alike_share_what_they_have_in_common() {
        let folder = Folder::new("seven-alike");
        let mut seed = 1u32;
        let noise: Vec<u8> = std::iter::repeat_with(|| {
            seed = seed.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
            (seed >> 24) as u8
        })
        .take(50_000)
        .collect();
        for number in 0..10 {
            folder.write(&format!("d/{number}.txt"), &noise);
        }
        let all = [folder.0.join("d")];
        let seven = pack(&all, None, &mut |_| {}).unwrap().after;
        let zip = zip::pack(&all, &mut |_| {}).unwrap().after;
        assert!(seven * 8 < zip, "{seven} and {zip}");
    }

    #[test]
    fn an_archive_that_is_not_whole_or_not_right_leaves_nothing() {
        let folder = Folder::new("seven-broken");
        let text: Vec<u8> = (0..60_000u32).flat_map(|n| (n * n).to_le_bytes()).collect();
        folder.write("a.txt", &text);
        let whole = fs::read(packed(&folder, "a.txt")).unwrap();
        let with = |change: &dyn Fn(&mut Vec<u8>)| {
            let mut bytes = whole.clone();
            change(&mut bytes);
            unpack(&folder.write("b.7z", &bytes), None, &mut |_| {})
                .unwrap_err()
                .reason
        };
        assert_eq!(with(&|bytes| bytes.truncate(whole.len() / 2)), Reason::Half);
        assert_eq!(with(&|bytes| bytes.truncate(whole.len() - 1)), Reason::Half);
        assert_eq!(
            with(&|bytes| *bytes = b"just some words, no archive at all".to_vec()),
            Reason::Read
        );
        assert_eq!(with(&|bytes| bytes.clear()), Reason::Read);
        assert_eq!(with(&|bytes| bytes[5000] ^= 0xff), Reason::Read);
        assert_eq!(folder.names(), ["a.7z", "a.txt", "b.7z"]);
    }

    #[test]
    fn a_password_hides_the_files_and_their_names() {
        let folder = Folder::new("seven-locked");
        folder.write("d/lương.txt", &b"abc ".repeat(20_000));
        let secret = |text: &str| Secret::new(text.into());
        let saved = pack(&[folder.0.join("d")], secret("mở ra").as_ref(), &mut |_| {}).unwrap();
        let name: Vec<u8> = "lương.txt".encode_utf16().flat_map(u16::to_le_bytes).collect();
        let bytes = fs::read(&saved.path).unwrap();
        assert!(!bytes.windows(name.len()).any(|part| part == name));
        assert!(is_locked(&saved.path));
        let with = |text: &str| unpack(&saved.path, secret(text).as_ref(), &mut |_| {});
        for wrong in ["", "mở", "mo ra"] {
            assert_eq!(with(wrong).unwrap_err().reason, Reason::Locked, "{wrong}");
        }
        assert_eq!(folder.names(), ["d", "d.7z"]);
        let (made, _) = with("mở ra").unwrap();
        assert_eq!(fs::read(made.join("lương.txt")).unwrap(), b"abc ".repeat(20_000));
    }

    #[test]
    fn a_file_that_cannot_be_read_is_told_about() {
        let folder = Folder::new("seven-gone");
        let gone = pack(&[folder.0.join("gone.txt")], None, &mut |_| {}).unwrap_err();
        assert_eq!(gone.reason, Reason::Read);
        assert!(folder.names().is_empty());
    }

    /// Packs the folder `PACK` with `PASSWORD`, or without one, for a look at it with 7-Zip.
    #[test]
    #[ignore = "makes an archive for other programs"]
    fn an_archive_for_others() {
        let secret = std::env::var("PASSWORD").ok().and_then(Secret::new);
        println!(
            "{:?}",
            pack(&[std::env::var("PACK").unwrap().into()], secret.as_ref(), &mut |_| {})
        );
    }
}
