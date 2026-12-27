//! Reads the words in a picture. The text recognition of Windows finds the lines and reads the languages it has a pack for.
//! Vietnamese is not one of them: when the picture is in it, `letters` reads the lines again. `lines` finds those that
//! Windows misses on photos.

use super::letters::{Letters, is_vietnamese};
use super::output::{Output, beside, stem};
use super::page::{Line, Page, Reading, lines, open};
use super::picture::{Pictures, opening};
use super::{Outcome, Reason, Trouble, extension};
use std::path::{Path, PathBuf};
use windows::Graphics::Imaging::{BitmapDecoder, BitmapFrame};
use windows::Media::Ocr::OcrEngine;
use windows::Storage::{FileAccessMode, StorageFile};
use windows::core::HSTRING;

/// Small letters are found better when the picture is enlarged up to this side.
const SIDE: u32 = 2000;
const MOST: u32 = 3;
/// Larger pictures are read smaller, for the sake of memory.
const PIXELS: f64 = 24e6;
/// A line that Windows did not find has to be at least this sure, or anything with stripes would have words. Real words
/// count this much more.
const FOUND: (f32, f32) = (0.8, 0.25);
/// Fewer letters than `LONG` have to be this sure: a leaf or a handle looks like one or two of them.
const SHORT: f32 = 0.95;
/// How many times better another reading of a line has to be than the one of Windows' line.
const BETTER: f32 = 1.03;
/// What stands before the lines of a list.
const DOTS: &str = "•·●○▪■-–—*+";
/// Shorter words than this look like too many others.
const LONG: usize = 4;
/// The language is Vietnamese when at least this part of the words has letters no other language has, or this one any
/// accent and all of them are words.
const VIETNAMESE: (f64, f64) = (0.15, 0.3);
/// Notepad of older Windows only knows this end of a line.
const LINE: &str = "\r\n";

pub(super) fn read(path: &Path) -> Outcome<(PathBuf, u64)> {
    Pictures::new()?.has_all(path)?;
    let words = words(path)?;
    if words.trim().is_empty() {
        return Err(Reason::NoText.into());
    }
    let out = Output::new(beside(path), &stem(path), "txt");
    std::fs::write(&out.path, words)?;
    let after = out.bytes();
    Ok((out.keep()?, after))
}

fn engine() -> Outcome<OcrEngine> {
    // Without a pack for a language of the user, whichever there is.
    OcrEngine::TryCreateFromUserProfileLanguages()
        .or_else(|_| OcrEngine::TryCreateFromLanguage(&OcrEngine::AvailableRecognizerLanguages()?.GetAt(0)?))
        .map_err(|e| Trouble::new(Reason::Codec, e))
}

fn words(path: &Path) -> Outcome<String> {
    let engine = engine()?;
    let letters = Letters::new()?;
    let read = |e: windows::core::Error| Trouble::new(Reason::Read, format!("{}: {e}", path.display()));
    let stream = StorageFile::GetFileFromPathAsync(&HSTRING::from(path))
        .and_then(|file| file.join())
        .and_then(|file| file.OpenAsync(FileAccessMode::Read)?.join())
        .map_err(read)?;
    let decoder = BitmapDecoder::CreateAsync(&stream)?
        .join()
        .map_err(|e| opening(path, e))?;
    // The pages of a fax. What moves shows the same words again and again.
    let pages = if matches!(extension(path).as_str(), "tif" | "tiff") {
        decoder.FrameCount()?
    } else {
        1
    };
    let mut all = String::new();
    for index in 0..pages {
        let page = page(&engine, &letters, &decoder.GetFrameAsync(index)?.join()?)?;
        if !all.is_empty() && !page.is_empty() {
            all.push_str(LINE);
        }
        all.push_str(&page);
    }
    Ok(all)
}

fn page(engine: &OcrEngine, letters: &Letters, picture: &BitmapFrame) -> Outcome<String> {
    let (width, height) = (picture.PixelWidth()?.max(1), picture.PixelHeight()?.max(1));
    let longer = f64::from(width.max(height));
    let least = (f64::from(OcrEngine::MaxImageDimension()?) / longer)
        .min((PIXELS / (f64::from(width) * f64::from(height))).sqrt())
        .min(1.0);
    let (first, bgra) = open(picture, least)?;
    let whole = Page::new(&bgra, first.PixelWidth()? as usize);
    drop(bgra);
    // Windows skips a line now and then. It hardly ever is the same one in another size.
    let times = f64::from((SIDE / longer as u32).clamp(1, MOST));
    let sizes = if times > 1.0 { [times, 1.0] } else { [1.0, 0.5] };
    let mut seen: Vec<Line> = Vec::new();
    let middle = whole.middle();
    for size in sizes {
        let found = if size == 1.0 {
            lines(engine, &first, size)?
        } else {
            lines(engine, &open(picture, least * size)?.0, size)?
        };
        for line in found {
            if !seen.iter().any(|known| known.is(&line, middle)) {
                let tilt = seen.first().map_or(line.tilt, |first| first.tilt);
                let line = line.tilted(tilt, middle);
                let at = line.place_among(seen.iter(), middle).unwrap_or(seen.len());
                seen.insert(at, line);
            }
        }
    }
    drop(first);
    let read = |line: Line| Ok((whole.read(&line, letters)?, line));
    let mut read_lines = with_dots(seen).into_iter().map(read).collect::<Outcome<Vec<_>>>()?;

    // On a photo it misses more.
    let smaller = (f64::from(super::lines::SIDE) / longer).min(least);
    let (small, bgra) = open(picture, smaller)?;
    let places = super::lines::find(&bgra, small.PixelWidth()? as usize, small.PixelHeight()? as usize)?;
    let found = places
        .into_iter()
        .map(|place| Line::found(place.larger(least / smaller), middle));
    let found = found.map(read).collect::<Outcome<Vec<_>>>()?;

    let sure = found.iter().filter(|(reading, _)| is_there(reading));
    let all: Vec<&str> = read_lines
        .iter()
        .chain(sure)
        .map(|(reading, _)| &reading.words[..])
        .collect();
    let vietnamese = is_in_vietnamese(&all, letters);
    for line in found {
        add(line, &mut read_lines, vietnamese, middle);
    }
    let mut words = String::new();
    for (reading, line) in &read_lines {
        let own = if vietnamese {
            with_others(&reading.words, &line.text, letters)
        } else if line.text.is_empty() {
            whole.alone(line, engine)?
        } else {
            line.text.clone()
        };
        if !own.is_empty() {
            words.extend([&line.mark[..], &own, LINE]);
        }
    }
    Ok(words)
}

/// The dots of a list go before their lines, and other lines without a letter go away.
fn with_dots(lines: Vec<Line>) -> Vec<Line> {
    let has_letters = |line: &Line| line.text.contains(char::is_alphanumeric);
    let (mut lines, dots): (Vec<Line>, Vec<Line>) = lines.into_iter().partition(has_letters);
    for dot in dots {
        let own = dot.text.trim();
        if own.chars().count() != 1 || !DOTS.contains(own) {
            continue;
        }
        let after = lines.iter_mut().filter_map(|line| Some((line.after(&dot)?, line)));
        if let Some((_, line)) = after.min_by(|(a, _), (b, _)| a.total_cmp(b)) {
            line.mark = format!("{own} ");
        }
    }
    lines
}

/// These are words, not only something that looks a little like them.
fn is_there(reading: &Reading) -> bool {
    match reading.letters() {
        0 | 1 => false,
        letters if letters < LONG => reading.sure >= SHORT,
        _ => reading.sure + reading.known * FOUND.1 >= FOUND.0,
    }
}

/// Adds a line that Windows did not find. Where it did, the better reading stays; only `letters` can tell that, and only
/// in its own language.
fn add((reading, mut line): (Reading, Line), lines: &mut Vec<(Reading, Line)>, own: bool, middle: (f64, f64)) {
    let is = |(_, known): &&(Reading, Line)| known.is(&line, middle);
    let same: Vec<&(Reading, Line)> = lines.iter().filter(is).collect();
    let better = if same.is_empty() {
        is_there(&reading)
    } else {
        let worth: f32 = same.iter().map(|(known, _)| known.worth()).sum();
        own && reading.worth() > worth * BETTER
    };
    if !better {
        return;
    }
    let mark = same.first().map(|(_, known)| known.mark.clone());
    // Still the better one for names and codes.
    let text: Vec<&str> = same.iter().map(|(_, known)| &known.text[..]).collect();
    let text = text.join(" ");
    lines.retain(|known| !is(&known));
    let known = lines.iter().map(|(_, known)| known);
    let at = line.place_among(known, middle).unwrap_or(lines.len());
    (line.mark, line.text) = (mark.unwrap_or_default(), text);
    lines.insert(at, (reading, line));
}

/// `own` with the names, codes and words of other languages in it as Windows read them, which knows those better.
fn with_others(own: &str, windows: &str, letters: &Letters) -> String {
    let other = |word: &str| {
        word.len() >= LONG && word.is_ascii() && word.contains(|c: char| c.is_alphabetic()) && !letters.knows(word)
    };
    let others: Vec<&str> = windows.split(' ').filter(|word| other(word)).collect();
    let same = |a: &str, b: &str| a.bytes().zip(b.bytes()).filter(|(a, b)| a == b).count();
    let word = |word| {
        // As long, and more than half of it the same.
        let like = |known: &&&str| known.len() == str::len(word) && same(known, word) * 2 > word.len();
        let found = others.iter().filter(like).max_by_key(|known| same(known, word));
        found.filter(|_| other(word)).map_or(word, |known| *known)
    };
    own.split(' ').map(word).collect::<Vec<&str>>().join(" ")
}

/// Read as Vietnamese, any other language gets a few of its letters too, but hardly any of its words.
fn is_in_vietnamese(lines: &[&str], letters: &Letters) -> bool {
    let words: Vec<&str> = lines.iter().flat_map(|line| line.split(' ')).collect();
    let words = words.iter().filter(|word| word.chars().any(char::is_alphabetic));
    let (mut all, mut own, mut accents) = (0.0, 0.0, 0.0);
    for word in words {
        all += 1.0;
        if letters.knows(word) {
            own += f64::from(word.chars().any(is_vietnamese));
            accents += f64::from(word.chars().any(|letter| letter.is_alphabetic() && !letter.is_ascii()));
        }
    }
    own > VIETNAMESE.0 * all || accents > VIETNAMESE.1 * all
}

#[cfg(test)]
mod tests {
    use super::*;

    fn line(text: &str, x: (f64, f64), y: (f64, f64)) -> Line {
        Line {
            text: text.to_owned(),
            x,
            y,
            tilt: 0.0,
            mark: String::new(),
        }
    }

    #[test]
    fn the_dots_of_a_list_go_before_its_lines() {
        // What Windows tells of a list: the title, two dots, and the lines after them. A speck is not a dot of a list.
        let lines = vec![
            line("Vän cön", (17.0, 165.0), (17.0, 32.0)),
            line("•", (31.0, 38.0), (57.0, 64.0)),
            line("•", (31.0, 38.0), (91.0, 98.0)),
            line(".", (700.0, 702.0), (60.0, 62.0)),
            line("Xoå nan", (52.0, 510.0), (52.0, 73.0)),
            line("Bién hiéu", (53.0, 433.0), (85.0, 107.0)),
        ];
        let told: Vec<String> = with_dots(lines)
            .iter()
            .map(|l| format!("{}{}", l.mark, l.text))
            .collect();
        assert_eq!(told, ["Vän cön", "• Xoå nan", "• Bién hiéu"]);
    }

    #[test]
    fn a_better_reading_takes_the_place_of_a_line() {
        let reading = |words: &str, sure: f32, known: f32| Reading {
            words: words.to_owned(),
            sure,
            known,
        };
        let first = || {
            vec![
                (reading("BỀ TÂM", 0.8, 0.4), line("BE TAM", (10.0, 90.0), (10.0, 30.0))),
                (
                    reading("BỂ BƠI", 0.9, 0.9),
                    line("BE BOI", (10.0, 90.0), (110.0, 130.0)),
                ),
            ]
        };
        let told = |words: &str, sure: f32, known: f32, y: (f64, f64), own: bool| {
            let mut lines = first();
            add(
                (reading(words, sure, known), line("", (8.0, 92.0), y)),
                &mut lines,
                own,
                (50.0, 70.0),
            );
            lines.into_iter().map(|(reading, _)| reading.words).collect::<Vec<_>>()
        };
        let mut lines = first();
        add(
            (reading("BỂ TẮM", 0.9, 0.9), line("", (8.0, 92.0), (8.0, 32.0))),
            &mut lines,
            true,
            (50.0, 70.0),
        );
        assert_eq!(lines[0].1.text, "BE TAM", "what Windows read stays known");
        let whole = "BỂ TẮM SỤC";
        assert_eq!(told(whole, 0.9, 0.9, (8.0, 32.0), true), [whole, "BỂ BƠI"]);
        assert_eq!(told(whole, 0.9, 0.9, (8.0, 32.0), false), ["BỀ TÂM", "BỂ BƠI"]);
        assert_eq!(told("BỀ TÂM", 0.8, 0.41, (8.0, 32.0), true), ["BỀ TÂM", "BỂ BƠI"]);
        // Between the two, and only when it looks like words.
        assert_eq!(
            told("LỄ TÂN", 0.68, 0.8, (60.0, 80.0), true),
            ["BỀ TÂM", "LỄ TÂN", "BỂ BƠI"]
        );
        assert_eq!(told("KÝ", 0.9, 1.0, (60.0, 80.0), true), ["BỀ TÂM", "BỂ BƠI"], "a leaf");
        assert_eq!(told("WC", 0.97, 0.0, (60.0, 80.0), true), ["BỀ TÂM", "WC", "BỂ BƠI"]);
        assert_eq!(told("@ ^ewsx", 0.79, 0.0, (60.0, 80.0), true), ["BỀ TÂM", "BỂ BƠI"]);
    }

    #[test]
    fn names_and_codes_come_from_windows() {
        let letters = Letters::new().unwrap();
        let both = |own: &str, windows: &str| with_others(own, windows, &letters);
        assert_eq!(
            both(
                "Mã AX-20391-Q77 của PostgreSOL, 250.000 đồng",
                "MA AX-20391-QZ7 cua PostgreSQL, 250.0OO dong"
            ),
            "Mã AX-20391-QZ7 của PostgreSQL, 250.000 đồng"
        );
        assert_eq!(both("trong nhà", "trang nhà"), "trong nhà", "a word stays");
    }

    #[test]
    fn the_language_shows_in_its_words() {
        let letters = Letters::new().unwrap();
        let is = |text: &str| is_in_vietnamese(&[text], &letters);
        assert!(is("Hôm nay trời nắng đẹp, đi dạo quanh hồ Gươm nhé!"));
        assert!(is(
            "Mở Settings → System trên Windows 11, chọn “Display” rồi kéo thanh trượt"
        ));
        assert!(!is("The quick brown fox jumps over the lazy đog near the river bank"));
        assert!(is("KIỂM LÀM THAM GIA PHÒNG CHÁY RỪG6"));
        for other in [
            "Une école à côté de la forêt, où l'été était très beau",
            "Où est-il allé ? Là, à côté du café, à gauche",
            "Él está aquí, tú también; mañana será más fácil, ¿sí o no?",
            "Não há pão só à noite, é já amanhã de manhã",
            "Die Bücher für Köln müssen übermorgen schön verpackt sein",
            "Così è la città: più tardi sarà già lunedì",
            "Příliš žluťoučký kůň úpěl ďábelské ódy",
        ] {
            assert!(!is(other), "{other}");
        }
        assert!(!is("") && !is("12:30 — 45%"));
    }
}
