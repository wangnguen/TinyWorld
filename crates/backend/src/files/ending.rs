//! Tells whether the end of a file is there. Windows opens many a picture whose download broke off and fills the rest with
//! something, without a word, and calls a video like that one without a codec.

use std::fs::File;
use std::io::{BufReader, Read, Seek, SeekFrom};
use std::path::Path;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum Ending {
    There,
    Missing,
    /// There is no mark at the end, which a few cameras leave out too: only the pixels tell.
    Unclear,
}

pub(super) fn ending(path: &Path) -> Ending {
    // A file that cannot be read is told about when it is opened.
    look(path).unwrap_or(Ending::There)
}

fn look(path: &Path) -> std::io::Result<Ending> {
    let mut file = File::open(path)?;
    let mut start = Vec::new();
    file.by_ref().take(8).read_to_end(&mut start)?;
    Ok(match &start[..] {
        [0xff, 0xd8, ..] => {
            // Nearly all of them end with the mark, and need no further look.
            let mut last = [0; 2];
            file.seek(SeekFrom::End(-2))?;
            file.read_exact(&mut last)?;
            if last == [0xff, 0xd9] {
                return Ok(Ending::There);
            }
            jpg(&std::fs::read(path)?)
        }
        b"\x89PNG\r\n\x1a\n" => png(file)?,
        [.., b'f', b't', b'y', b'p'] => boxes(file)?,
        _ => Ending::There,
    })
}

/// The file is shorter than it says. That alone proves nothing: a program that did not know the length yet writes any. Only
/// asked about a picture that Windows cannot open.
pub(super) fn is_short(path: &Path) -> bool {
    let look = || -> std::io::Result<bool> {
        let mut file = File::open(path)?;
        let mut start = [0; 12];
        file.read_exact(&mut start)?;
        let told = match start {
            [b'R', b'I', b'F', b'F', a, b, c, d, b'W', b'E', b'B', b'P'] => {
                u64::from(u32::from_le_bytes([a, b, c, d])) + 8
            }
            [b'B', b'M', a, b, c, d, ..] => u64::from(u32::from_le_bytes([a, b, c, d])),
            _ => 0,
        };
        Ok(file.metadata()?.len() < told)
    };
    look().unwrap_or(false)
}

fn jpg(bytes: &[u8]) -> Ending {
    let mut at = 2;
    // From mark to mark. What lies between them is a part of the picture.
    while let Some(next) = bytes.get(at..).and_then(|rest| rest.iter().position(|b| *b == 0xff)) {
        at += next;
        let Some(&mark) = bytes.get(at + 1) else { break };
        at += match mark {
            0xd9 => return Ending::There,
            0xff => 1,
            0x00 | 0x01 | 0xd0..=0xd8 => 2,
            _ => {
                let length = bytes
                    .get(at + 2..at + 4)
                    .map_or(0, |b| u16::from_be_bytes([b[0], b[1]]));
                2 + usize::from(length)
            }
        };
    }
    if at > bytes.len() {
        Ending::Missing
    } else {
        Ending::Unclear
    }
}

/// HEIC and AVIF, and most videos: boxes, each with its length and its name before it.
fn boxes(mut file: File) -> std::io::Result<Ending> {
    /// Those that are cut off somewhere. Anything else after the last box is a note some program left there.
    const NAMES: [&[u8; 4]; 9] = [
        b"ftyp", b"free", b"mdat", b"meta", b"moof", b"moov", b"skip", b"uuid", b"wide",
    ];
    let length = file.metadata()?.len();
    let (mut at, mut has_index) = (0, false);
    loop {
        file.seek(SeekFrom::Start(at))?;
        let mut start = Vec::new();
        file.by_ref().take(16).read_to_end(&mut start)?;
        let Some((&[a, b, c, d, ref name @ ..], more)) = start.split_first_chunk::<8>() else {
            break;
        };
        let size = match u64::from(u32::from_be_bytes([a, b, c, d])) {
            1 => more.try_into().map_or(u64::MAX, u64::from_be_bytes),
            size => size,
        };
        let is_known = NAMES.contains(&name);
        has_index |= matches!(name, b"moov" | b"moof" | b"meta");
        // The last one may go on to the end, whatever that is.
        if !is_known && at.saturating_add(size) > length || size < 8 {
            break;
        }
        at = at.saturating_add(size);
        if at > length {
            return Ok(Ending::Missing);
        }
    }
    // What is in it stands in one of them, which often comes last.
    Ok(if has_index { Ending::There } else { Ending::Missing })
}

fn png(file: File) -> std::io::Result<Ending> {
    let length = file.metadata()?.len();
    let mut file = BufReader::new(file);
    let mut at = 8;
    // The length of a chunk and its name; after what is in it comes a sum of four bytes.
    while at + 8 <= length {
        let mut start = [0; 8];
        file.read_exact(&mut start)?;
        let [a, b, c, d, name @ ..] = start;
        if &name == b"IEND" {
            return Ok(Ending::There);
        }
        let more = u64::from(u32::from_be_bytes([a, b, c, d])) + 4;
        at += 8 + more;
        // Without letters in its name it is not a chunk: the place was kept free for what never came.
        if at > length || !name.iter().all(u8::is_ascii_alphabetic) {
            return Ok(Ending::Missing);
        }
        file.seek_relative(more as i64)?;
    }
    // Only the mark at the end is missing.
    Ok(Ending::There)
}

#[cfg(test)]
mod tests {
    use super::super::output::tests::Folder;
    use super::*;

    #[test]
    fn a_jpg_without_its_end_shows() {
        // A small picture inside the first part, with an end of its own; a size; the pixels; the end.
        let jpg_of = |end: &[u8]| {
            let mut bytes = vec![0xff, 0xd8, 0xff, 0xe1, 0, 6, 0xff, 0xd8, 0xff, 0xd9];
            bytes.extend([0xff, 0xc0, 0, 3, 8, 0xff, 0xda, 0, 3, 1, 7, 0xff, 0, 9, 0xff, 0xd1, 5]);
            bytes.extend(end);
            jpg(&bytes)
        };
        assert_eq!(jpg_of(&[0xff, 0xd9]), Ending::There);
        assert_eq!(jpg_of(&[0xff, 0xd9, 0, 0, b'S', b'E']), Ending::There, "more after it");
        assert_eq!(jpg_of(&[]), Ending::Unclear);
        assert_eq!(jpg_of(&[0xff]), Ending::Unclear);
        assert_eq!(
            jpg_of(&[0xff, 0xc4, 0, 40, 1]),
            Ending::Missing,
            "in the middle of a table"
        );
    }

    #[test]
    fn a_file_says_how_long_it_is() {
        let folder = Folder::new("ending");
        let is = |name: &str, bytes: &[u8]| ending(&folder.write(name, bytes));
        let short = |name: &str, bytes: &[u8]| is_short(&folder.write(name, bytes));
        let webp = b"RIFF\x0c\0\0\0WEBPVP8 abcd";
        assert!(!short("a.webp", webp) && short("b.webp", &webp[..15]));
        assert!(!short("a.bmp", b"BM\x0c\0\0\0\0\0\0\0\0\0") && short("b.bmp", b"BM\x0d\0\0\0\0\0\0\0\0\0"));
        // Written without knowing the length yet.
        assert_eq!(is("a.wav", b"RIFF\xff\xff\xff\xffWAVEfmt "), Ending::There);
        assert!(!short("a.wav", b"RIFF\xff\xff\xff\xffWAVEfmt "));

        let png = b"\x89PNG\r\n\x1a\n\0\0\0\x02IDATabsum0\0\0\0\0IENDsum1";
        assert_eq!(is("a.png", png), Ending::There);
        for length in 16..22 {
            assert_eq!(is("b.png", &png[..length]), Ending::Missing, "{length}");
        }
        assert_eq!(is("c.png", &png[..png.len() - 4]), Ending::There, "only its sum");
        assert_eq!(is("d.png", &png[..22]), Ending::There, "only the mark");
        assert_eq!(
            is("e.png", &[&png[..22], &[0; 90]].concat()),
            Ending::Missing,
            "kept free"
        );

        let heic = b"\0\0\0\x0cftypheic\0\0\0\x01mdat\0\0\0\0\0\0\0\x12ab\0\0\0\x09metac";
        assert_eq!(is("a.heic", heic), Ending::There);
        for length in 12..heic.len() {
            assert_eq!(is("b.heic", &heic[..length]), Ending::Missing, "{length}");
        }
        for more in [
            &b"\0\0\0"[..],
            b"\r\n",
            b"TAGName of a song",
            b"made with love\n",
            &[0; 40],
        ] {
            assert_eq!(is("c.heic", &[heic, more].concat()), Ending::There, "{more:?}");
        }
        let open = b"\0\0\0\x0cftypheic\0\0\0\x09metac\0\0\0\0mdatabc";
        assert_eq!(is("d.heic", open), Ending::There, "up to the end");
        assert_eq!(is("a.jpg", b"\xff\xd8\xff\xd9"), Ending::There);
        assert_eq!(is("empty.jpg", b""), Ending::There, "told about when it is opened");
        assert_eq!(ending(Path::new("Z:/nowhere/a.jpg")), Ending::There);
    }
}
