//! Reads the words in a picture. The text recognition of Windows finds the lines and reads the languages it has a pack for.
//! Vietnamese is not one of them: when the picture is in it, `letters` reads the lines again. In plain letters, as in English
//! and code, `blend` takes the better of both. `lines` finds those that Windows misses on photos.

use super::blend::{blend, is_code, is_plain};
use super::letters::{Letters, is_vietnamese, may_miss_hats};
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
/// A line that has more than this many times the letters of what was seen of it before was seen in pieces.
const PIECE: usize = 2;
/// What stands before the lines of a list.
const DOTS: &str = "•·●○▪■-–—*+";
/// Those of them that are nothing else in a text. `letters` takes them for "®", "«" or a dash.
const ROUND: &str = "•●○▪■";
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
            see(line, &mut seen, middle);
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
    let mut found = found.map(read).collect::<Outcome<Vec<_>>>()?;
    share_hats(&mut read_lines, &mut found, letters, middle);

    let sure = found.iter().filter(|(reading, _)| is_there(reading));
    let all: Vec<&str> = read_lines
        .iter()
        .chain(sure)
        .map(|(reading, _)| &reading.words[..])
        .collect();
    let vietnamese = is_in_vietnamese(&all, letters);
    let read_lines = together(read_lines, found, vietnamese, middle);
    let mut words = String::new();
    for (reading, line) in &read_lines {
        let own = if vietnamese {
            code(&reading.words, &line.text, letters)
                .unwrap_or_else(|| with_dot(with_others(&reading.words, &line.text, letters), &line.text))
        } else {
            let alone = if line.text.is_empty() || is_piece(&line.text, reading) {
                whole.alone(line, engine)?
            } else {
                String::new()
            };
            let windows = if alone.is_empty() { line.text.clone() } else { alone };
            blend(&reading.words, &windows).unwrap_or(windows)
        };
        if !own.is_empty() {
            words.extend([&line.mark[..], &own, LINE]);
        }
    }
    Ok(words)
}

fn letters_in(text: &str) -> usize {
    text.chars().filter(|c| c.is_alphanumeric()).count()
}

/// Whether `windows`, in plain letters, is only a piece of the line that was read.
fn is_piece(windows: &str, reading: &Reading) -> bool {
    is_plain(windows) && letters_in(windows) * PIECE < letters_in(&reading.words)
}

/// Adds a line that Windows found in another size. Of one it knew already, the reading before stays, unless that was only
/// the beginning of it or another small piece.
fn see(line: Line, seen: &mut Vec<Line>, middle: (f64, f64)) {
    let is = |known: &Line| known.is(&line, middle);
    let mut same = seen.iter().filter(|known| is(known)).peekable();
    let known = |line: &Line| letters_in(&line.text);
    if same.peek().is_some() && same.map(known).sum::<usize>() * PIECE >= known(&line) {
        return;
    }
    let tilt = seen.first().map_or(line.tilt, |first| first.tilt);
    seen.retain(|known| !is(known));
    let line = line.tilted(tilt, middle);
    let at = line.place_among(seen.iter(), middle).unwrap_or(seen.len());
    seen.insert(at, line);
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

/// A line of code in a text in Vietnamese. `None` when it has words of the language: Windows does not know their accents.
fn code(own: &str, windows: &str, letters: &Letters) -> Option<String> {
    let words = own
        .split(' ')
        .filter(|word| !word.is_ascii() && letters.knows(word))
        .count();
    // The only command that looks like one.
    let commands = windows.split(' ').filter(|word| *word == "cd").count();
    (is_code(windows) && words <= commands).then(|| blend(own, windows))?
}

/// `own` with the dot of a list before it that `windows` begins with.
fn with_dot(own: String, windows: &str) -> String {
    let Some((dot, _)) = windows
        .split_once(' ')
        .filter(|(dot, _)| dot.chars().count() == 1 && ROUND.contains(dot))
    else {
        return own;
    };
    let is_sign = |first: &str| first.chars().count() == 1 && !first.contains(char::is_alphanumeric);
    let rest = match own.split_once(' ') {
        Some((first, rest)) if is_sign(first) => rest.trim_start(),
        _ => &own,
    };
    format!("{dot} {rest}")
}

/// These are words, not only something that looks a little like them.
fn is_there(reading: &Reading) -> bool {
    match reading.letters() {
        0 | 1 => false,
        letters if letters < LONG => reading.sure >= SHORT,
        _ => reading.sure + reading.known * FOUND.1 >= FOUND.0,
    }
}

/// Two readings of the same line in capitals may each miss the hats of other letters.
fn share_hats(lines: &mut [(Reading, Line)], found: &mut [(Reading, Line)], letters: &Letters, middle: (f64, f64)) {
    for (reading, line) in found.iter_mut().filter(|(reading, _)| may_miss_hats(&reading.words)) {
        for (known, _) in lines.iter_mut().filter(|(_, known)| known.is(line, middle)) {
            known.words = letters.with_hats(&known.words, &reading.words).join(" ");
            reading.words = letters.with_hats(&reading.words, &known.words).join(" ");
        }
    }
}

/// The lines of Windows with those it did not find. Windows takes fur or a face for words now and then: where `letters` sees
/// no letter in its own language there is none, and what else is found there has to be as sure as anywhere.
fn together(
    mut lines: Vec<(Reading, Line)>,
    found: Vec<(Reading, Line)>,
    own: bool,
    middle: (f64, f64),
) -> Vec<(Reading, Line)> {
    if own {
        lines.retain(|(reading, _)| reading.words.contains(char::is_alphanumeric));
    }
    for line in found {
        add(line, &mut lines, own, middle);
    }
    lines
}

/// Adds a line that Windows did not find. Where it did, the better reading stays; only `letters` can tell that, and only
/// in its own language. In others it takes the place of the pieces that Windows made of a line.
fn add((reading, mut line): (Reading, Line), lines: &mut Vec<(Reading, Line)>, own: bool, middle: (f64, f64)) {
    let is = |(_, known): &&(Reading, Line)| known.is(&line, middle);
    let mut same: Vec<&(Reading, Line)> = lines.iter().filter(is).collect();
    same.sort_by(|(_, a), (_, b)| a.x.0.total_cmp(&b.x.0));
    // Still the better one for names and codes.
    let text: Vec<&str> = same.iter().map(|(_, known)| &known.text[..]).collect();
    let text = text.join(" ");
    let better = if same.is_empty() {
        is_there(&reading)
    } else if own {
        let worth: f32 = same.iter().map(|(known, _)| known.worth()).sum();
        // Code in pieces is in the wrong order.
        let whole = same.len() > 1 && is_code(&text);
        reading.worth() * if whole { BETTER } else { 1.0 } > worth * if whole { 1.0 } else { BETTER }
    } else if text.trim().is_empty() || !is_there(&reading) {
        // Not over another line that Windows did not find.
        false
    } else {
        is_piece(&text, &reading) || (same.len() > 1 && blend(&reading.words, &text).is_some())
    };
    if !better {
        return;
    }
    let mark = same.first().map(|(_, known)| known.mark.clone());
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
    fn code_stays_code_between_vietnamese() {
        let letters = Letters::new().unwrap();
        let told = |own: &str, windows: &str| code(own, windows, &letters);
        assert_eq!(
            told("cả apps/desktop && pnpm dev", "cd apps/desktop && pnpm dev").as_deref(),
            Some("cd apps/desktop && pnpm dev")
        );
        assert_eq!(
            told("rồi mở http://localhost:3000", "rbi md http://localhost:3000"),
            None
        );
        assert_eq!(told("Ký tên", "Ky ten"), None);
    }

    #[test]
    fn a_dot_is_read_as_one() {
        let told = |own: &str, windows: &str| with_dot(own.to_owned(), windows);
        assert_eq!(told("®  Ảnh có hai lỗi", "• Ånh cé hai löi"), "• Ảnh có hai lỗi");
        assert_eq!(told("« Tiền nước", "• Tién nudc"), "• Tiền nước");
        assert_eq!(told("Tiền nước", "• Tién nudc"), "• Tiền nước", "it was left out");
        assert_eq!(told("“Đẹp” lắm", "• \"Dep\" läm"), "• “Đẹp” lắm");
        for (own, windows) in [
            ("- Tiền nước", "- Tién nudc"),
            ("© Tiền nước", "O Tién nudc"),
            ("Tiền", "•"),
        ] {
            assert_eq!(told(own, windows), own);
        }
    }

    #[test]
    fn a_whole_line_takes_the_place_of_its_beginning() {
        let told = |again: Line| {
            let mut seen = vec![
                line("usertest_b145", (32.0, 126.0), (278.0, 292.0)),
                line("use", (32.0, 48.0), (298.0, 310.0)),
                line("usertest_b161", (32.0, 122.0), (336.0, 349.0)),
                line("Name", (300.0, 340.0), (278.0, 292.0)),
                line("Role", (500.0, 540.0), (278.0, 292.0)),
            ];
            see(again, &mut seen, (450.0, 324.0));
            seen.into_iter().map(|line| line.text).collect::<Vec<_>>()
        };
        let before = ["usertest_b145", "use", "usertest_b161", "Name", "Role"];
        let mut whole = before;
        whole[1] = "usertest b145@example.com";
        assert_eq!(told(line(whole[1], (33.0, 260.0), (298.0, 310.0))), whole);
        assert_eq!(told(line("usertest_bl45", (33.0, 126.0), (279.0, 292.0))), before);
        // Two columns that run together in another size.
        assert_eq!(told(line("Name Role", (300.0, 540.0), (278.0, 292.0))), before);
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
    fn a_whole_line_takes_the_place_of_pieces_in_english() {
        let reading = |words: &str, sure: f32| Reading {
            words: words.to_owned(),
            sure,
            known: 0.0,
        };
        let first = || {
            vec![
                (
                    reading("= require('fs');", 0.9),
                    line("= require('fs');", (90.0, 220.0), (10.0, 30.0)),
                ),
                (reading("const fs", 0.9), line("const fs", (10.0, 80.0), (11.0, 29.0))),
                (reading("mai", 0.9), line("mai", (10.0, 30.0), (60.0, 80.0))),
                (
                    reading("A line of its own", 0.9),
                    line("", (10.0, 220.0), (110.0, 130.0)),
                ),
            ]
        };
        let told = |words: &str, sure: f32, y: (f64, f64)| {
            let lines = together(
                first(),
                vec![(reading(words, sure), line("", (8.0, 222.0), y))],
                false,
                (115.0, 70.0),
            );
            lines.into_iter().map(|(_, line)| line.text).collect::<Vec<_>>()
        };
        let before = ["= require('fs');", "const fs", "mai", ""];
        assert_eq!(
            told("const fs = require('fs')", 0.9, (8.0, 32.0)),
            ["const fs = require('fs');", "mai", ""]
        );
        assert_eq!(told("Something else entirely", 0.9, (8.0, 32.0)), before);
        assert_eq!(told("mail@example.com", 0.5, (58.0, 82.0)), before);
        let lines = together(
            first(),
            vec![(reading("er", 0.99), line("", (10.0, 40.0), (112.0, 128.0)))],
            false,
            (115.0, 70.0),
        );
        assert_eq!(
            lines[3].0.words, "A line of its own",
            "a small piece does not take its place"
        );
        let lines = together(
            first(),
            vec![(reading("mail@example.com", 0.9), line("", (8.0, 222.0), (58.0, 82.0)))],
            false,
            (115.0, 70.0),
        );
        assert_eq!(
            (&lines[2].0.words[..], &lines[2].1.text[..]),
            ("mail@example.com", "mai")
        );
        assert!(is_piece("mai", &lines[2].0) && !is_piece("日本", &lines[2].0));
    }

    #[test]
    fn a_face_is_not_a_line() {
        let reading = |words: &str, sure: f32, known: f32| Reading {
            words: words.to_owned(),
            sure,
            known,
        };
        // A poster with an animal: Windows reads its face as "fee", and its eye looks a little like two letters.
        let told = |eye: f32, own: bool| {
            let lines = vec![
                (
                    reading("Mời MỔ", 0.82, 0.9),
                    line("Mdl Md", (96.0, 1224.0), (160.0, 632.0)),
                ),
                (reading("®", 0.93, 0.0), line("fee", (1440.0, 2488.0), (384.0, 1256.0))),
            ];
            let found = vec![
                (reading("LẾ", eye, 0.0), line("", (1534.0, 1688.0), (792.0, 937.0))),
                (reading("MÁY LÊN", 0.91, 0.89), line("", (1.0, 1347.0), (640.0, 1096.0))),
            ];
            let lines = together(lines, found, own, (1305.5, 815.5));
            lines.into_iter().map(|(reading, _)| reading.words).collect::<Vec<_>>()
        };
        assert_eq!(told(0.8, true), ["Mời MỔ", "MÁY LÊN"]);
        assert_eq!(told(0.97, true), ["Mời MỔ", "LẾ", "MÁY LÊN"], "real words stay");
        assert_eq!(
            told(0.8, false),
            ["Mời MỔ", "®", "MÁY LÊN"],
            "`letters` does not know others"
        );
    }

    #[test]
    fn hats_are_shared_by_two_readings_of_a_line() {
        let letters = Letters::new().unwrap();
        let of = |words: &str, y: (f64, f64)| {
            let words = words.to_owned();
            let (sure, known) = (0.9, 0.9);
            (Reading { words, sure, known }, line("", (10.0, 90.0), y))
        };
        let mut lines = vec![of("CẤM VÀO CÔNG", (10.0, 30.0)), of("TÀNG", (110.0, 130.0))];
        let mut found = vec![of("CÁM VÀO CỔNG", (8.0, 32.0)), of("TẦNG", (60.0, 80.0))];
        share_hats(&mut lines, &mut found, &letters, (50.0, 70.0));
        let told = |lines: &[(Reading, Line)]| lines.iter().map(|(r, _)| r.words.clone()).collect::<Vec<_>>();
        assert_eq!(told(&lines), ["CẤM VÀO CÔNG", "TÀNG"]);
        assert_eq!(told(&found), ["CẤM VÀO CỔNG", "TẦNG"]);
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
