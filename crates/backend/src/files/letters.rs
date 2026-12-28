//! Reads one line of Vietnamese. The text recognition of Windows finds where the lines are but does not know the language.
//! The model and the words are those of Tesseract (assets/models).

use super::Outcome;
use super::model::Model;
use super::plane::Plane;
use std::collections::HashMap;
use tinyworld_core::text::fold_vi;

const MODEL: &[u8] = include_bytes!("../../../../assets/models/vietnamese.onnx");
/// The letters the model tells apart, on the first line, and all words, sorted. The letter that is empty stands for
/// nothing new.
const TEXTS: &str = include_str!("../../../../assets/models/vietnamese.txt");
/// Height of a line for the model.
const HEIGHT: usize = 48;
/// How many readings of a word are followed at once, and how likely a letter has to be to count.
const READINGS: usize = 8;
const LEAST: f32 = 1e-3;
/// How much more a reading counts that is a word (the logarithm of how many times).
const WORD: f64 = 3.0;
/// The letters of the longest word, "nghiêng".
const LONGEST: usize = 7;

pub(super) struct Letters {
    model: Model,
    letters: Vec<&'static str>,
    words: Vec<&'static str>,
    space: usize,
    nothing: usize,
}

/// The capitals that can have a hat, without and with it, in the same order.
const BARE: &str = "AÁÀẢÃẠEÉÈẺẼẸOÓÒỎÕỌ";
const HATS: &str = "ÂẤẦẨẪẬÊẾỀỂỄỆÔỐỒỔỖỘ";

/// Which letters were seen, how likely with a gap behind the last one and without.
type Reading = (Vec<usize>, (f64, f64));

impl Letters {
    pub fn new() -> Outcome<Self> {
        let (letters, words) = TEXTS.split_once('\n').unwrap_or_default();
        let letters: Vec<&str> = letters.split('\t').collect();
        let place = |letter: &str| letters.iter().position(|l| *l == letter).unwrap_or_default();
        Ok(Self {
            model: Model::load(MODEL)?,
            space: place(" "),
            nothing: place(""),
            words: words.lines().collect(),
            letters,
        })
    }

    /// The words on `line`, which holds how light each place is, and how sure the letters are (0 to 1). It is read this
    /// many times as wide as it is.
    pub fn read(&self, line: &Plane, wider: f64) -> Outcome<(String, f32)> {
        let width = (line.width * HEIGHT) as f64 / line.height as f64 * wider;
        let width = (width.ceil() as usize).max(HEIGHT / 2);
        let mut line = line.resized(line.whole(), width, HEIGHT);
        darken(&mut line);
        let seen = self.model.run(1, width, line.values)?;
        let steps: Vec<&[f32]> = seen.chunks_exact(self.letters.len()).collect();
        let sure = (steps.iter())
            .map(|step| (best(step), step[best(step)]))
            .filter(|(letter, _)| *letter != self.nothing && *letter != self.space);
        let (count, sum) = sure.fold((0.0, 0.0), |(count, sum), (_, sure)| (count + 1.0, sum + sure));
        let is_space = |step: &&[f32]| best(step) == self.space;
        let words = steps
            .split(|step| is_space(step))
            .filter(|word| word.iter().any(|step| best(step) != self.nothing));
        let words: Vec<String> = words
            .map(|word| self.word(word))
            .filter(|word| !word.is_empty())
            .collect();
        Ok((words.join(" "), sum / f32::max(count, 1.0)))
    }

    /// The likeliest reading of the steps of one word.
    fn word(&self, steps: &[&[f32]]) -> String {
        let mut readings: Vec<Reading> = vec![(Vec::new(), (1.0, 0.0))];
        for step in steps {
            let mut next: HashMap<Vec<usize>, (f64, f64)> = HashMap::new();
            for (seen, (gap, none)) in &readings {
                for (letter, &likely) in step.iter().enumerate().filter(|(_, v)| **v > LEAST) {
                    let likely = f64::from(likely);
                    if letter == self.nothing {
                        next.entry(seen.clone()).or_default().0 += (gap + none) * likely;
                        continue;
                    }
                    let again = seen.last() == Some(&letter);
                    if again {
                        // The same letter goes on. After a gap it is another one.
                        next.entry(seen.clone()).or_default().1 += none * likely;
                    }
                    let mut longer = seen.clone();
                    longer.push(letter);
                    next.entry(longer).or_default().1 += likely * if again { *gap } else { gap + none };
                }
            }
            readings = next.into_iter().collect();
            readings.sort_by(|(a, x), (b, y)| (y.0 + y.1).total_cmp(&(x.0 + x.1)).then_with(|| a.cmp(b)));
            readings.truncate(READINGS);
            // Long words would come too close to 0.
            let sum: f64 = readings.iter().map(|(_, (gap, none))| gap + none).sum();
            readings
                .iter_mut()
                .for_each(|(_, (gap, none))| (*gap, *none) = (*gap / sum, *none / sum));
        }
        let told = readings.into_iter().map(|(seen, (gap, none))| {
            let word: String = seen.iter().map(|&letter| self.letters[letter]).collect();
            let more = if self.knows(&word) { WORD } else { 0.0 };
            (word, (gap + none).ln() + more)
        });
        let word = told
            .max_by(|(_, a), (_, b)| a.total_cmp(b))
            .map_or_else(String::new, |(word, _)| word);
        self.apart(&word).unwrap_or(word)
    }

    /// "TOÀNDÂN" is "TOÀN DÂN": on signs the gaps are narrow. Only what is no word and falls into words without a rest,
    /// into the fewest there are.
    fn apart(&self, word: &str) -> Option<String> {
        let inner = word.trim_matches(|c: char| !c.is_alphanumeric());
        if inner.is_ascii() || !inner.chars().all(char::is_alphabetic) || self.knows(inner) {
            return None;
        }
        let ends: Vec<usize> = (inner.char_indices().map(|(at, _)| at)).chain([inner.len()]).collect();
        // The fewest words up to each letter, and where the last of them starts.
        let mut ways: Vec<Option<(usize, usize)>> = vec![Some((0, 0))];
        for end in 1..ends.len() {
            let starts = end.saturating_sub(LONGEST)..(end - 1);
            let way = starts
                .filter(|&start| self.knows(&inner[ends[start]..ends[end]]))
                .filter_map(|start| Some((ways[start]?.0 + 1, start)));
            let way = way.min();
            ways.push(way);
        }
        let mut words = Vec::new();
        let mut end = ends.len() - 1;
        while end > 0 {
            let (_, start) = ways[end]?;
            words.push(&inner[ends[start]..ends[end]]);
            end = start;
        }
        words.reverse();
        let words = words.join(" ");
        Some(word.replacen(inner, &words, 1))
    }

    /// The words of `line`, in capitals, with the hats that only `other` has, a second reading of the same line, where that
    /// makes a word.
    pub fn with_hats(&self, line: &str, other: &str) -> Vec<String> {
        let mut others = other.split(' ');
        let words = line.split(' ').map(|word| {
            // The other one may have its gaps elsewhere: goes on to the same letters, if they come.
            let mut ahead = others.clone();
            let Some(other) = ahead.find(|other| bare(other) == bare(word)) else {
                return word.to_owned();
            };
            others = ahead;
            let letters = word.chars().zip(other.chars());
            let hats: String = letters
                .map(|(letter, other)| match (place(BARE, letter), place(HATS, other)) {
                    (Some(at), Some(_)) => HATS.chars().nth(at).unwrap_or(letter),
                    _ => letter,
                })
                .collect();
            if self.knows(&hats) { hats } else { word.to_owned() }
        });
        words.collect()
    }

    /// Whether this is a word, whatever stands around it and however it is written.
    pub fn knows(&self, word: &str) -> bool {
        let word = word.trim_matches(|c: char| !c.is_alphanumeric());
        let is_word = |word: &str| self.words.binary_search(&word).is_ok();
        let small = word.to_lowercase();
        !word.is_empty() && (is_word(word) || is_word(&small) || is_word(&capital(&small)))
    }
}

fn place(letters: &str, letter: char) -> Option<usize> {
    letters.chars().position(|known| known == letter)
}

/// The letters of a word without what stands above and below them.
fn bare(word: &str) -> Vec<String> {
    let bare = |letter: char| fold_vi(letter.encode_utf8(&mut [0; 4]));
    word.chars().map(bare).collect()
}

/// Whether most letters are capitals and one of them could have a hat that was not seen.
pub(super) fn may_miss_hats(words: &str) -> bool {
    let large = words.chars().filter(|letter| letter.is_uppercase()).count();
    let small = words.chars().filter(|letter| letter.is_lowercase()).count();
    large > 1 && large > small && words.chars().any(|letter| place(BARE, letter).is_some())
}

/// A letter that only Vietnamese has.
pub(super) fn is_vietnamese(letter: char) -> bool {
    "ăđĩũơư".contains(letter.to_lowercase().next().unwrap_or(letter)) || ('\u{1ea0}'..='\u{1ef9}').contains(&letter)
}

fn capital(word: &str) -> String {
    let mut letters = word.chars();
    let first = letters.next().into_iter().flat_map(char::to_uppercase);
    first.chain(letters).collect()
}

fn best(step: &[f32]) -> usize {
    let likelier = |(_, a): &(usize, &f32), (_, b): &(usize, &f32)| a.total_cmp(b);
    step.iter().enumerate().max_by(likelier).map_or(0, |(i, _)| i)
}

/// The value that this part of all is below.
fn below(sorted: &[f32], part: f32) -> Option<f32> {
    sorted
        .get(((sorted.len().max(1) - 1) as f32 * part).round() as usize)
        .copied()
}

/// Dark letters on a light ground, from -1 for the ink to 1 for the paper, the way the model learned to read. As Tesseract
/// does, ink and paper are told apart in the middle of the line, where the letters are.
fn darken(line: &mut Plane) {
    let sorted = |mut values: Vec<f32>| {
        values.sort_by(f32::total_cmp);
        values
    };
    let all = sorted(line.values.clone());
    let at = |part| below(&all, part).unwrap_or_default();
    if at(0.5) - at(0.05) < at(0.95) - at(0.5) {
        // There is more ground than ink.
        line.values.iter_mut().for_each(|v| *v = 255.0 - *v);
    }
    let middle = &line.values[line.height / 2 * line.width..][..line.width];
    let turns = |up: f32| -> Vec<f32> {
        let turn = |three: &&[f32]| {
            let (before, after) = ((three[1] - three[0]) * up, (three[1] - three[2]) * up);
            before >= 0.0 && after >= 0.0 && before + after > 0.0
        };
        sorted(middle.windows(3).filter(turn).map(|three| three[1]).collect())
    };
    let ink = below(&turns(-1.0), 0.25).unwrap_or(0.0);
    let paper = below(&turns(1.0), 0.75).unwrap_or(255.0);
    let half = ((paper - ink) / 2.0).max(1.0);
    line.values.iter_mut().for_each(|v| *v = (*v - ink) / half - 1.0);
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn it_knows_words_however_they_are_written() {
        let letters = Letters::new().unwrap();
        assert_eq!(letters.letters[letters.space], " ");
        assert_eq!(letters.letters[letters.nothing], "");
        for word in ["người", "Người", "NGƯỜI", "“đẹp”,", "Nguyễn"] {
            assert!(letters.knows(word), "{word}");
        }
        for word in ["ngườii", "phàằn", "", "..."] {
            assert!(!letters.knows(word), "{word}");
        }
        assert!("ăĐơƯạỹ".chars().all(is_vietnamese) && !"éàçñöêâõ".chars().any(is_vietnamese));
    }

    #[test]
    fn words_without_gaps_come_apart() {
        let letters = Letters::new().unwrap();
        for (seen, words) in [
            ("TOÀNDÂNTÍCHCỰC", "TOÀN DÂN TÍCH CỰC"),
            ("TỈNHHẢIDƯƠNG,", "TỈNH HẢI DƯƠNG,"),
            ("CHỮACHÁYRỪNG", "CHỮA CHÁY RỪNG"),
        ] {
            assert_eq!(letters.apart(seen).as_deref(), Some(words));
        }
        for whole in ["người", "Windows", "phằn", "lớpxz", "ệệệ", "", "“"] {
            assert_eq!(letters.apart(whole), None, "{whole}");
        }
    }

    #[test]
    fn hats_come_from_another_reading() {
        let letters = Letters::new().unwrap();
        let told = |line: &str, other: &str| letters.with_hats(line, other).join(" ");
        assert_eq!(told("LÓI RA CÀU THANG", "LÔI RA CÂU THANG"), "LỐI RA CẦU THANG");
        assert_eq!(told("TÀNG 3: VÈ ĐÍCH", "TẦNG3: TẦNG 3: VÊ ĐICH"), "TẦNG 3: VỀ ĐÍCH");
        assert_eq!(told("BÁN ĐÈN", "BẤN DÈN"), "BÁN ĐÈN", "that is no word");
        assert_eq!(told("ĐỘC LẬP", "ĐÓC LÁP"), "ĐỘC LẬP", "none goes away");
        assert!(may_miss_hats("LÓI RA") && !may_miss_hats("Lối ra") && !may_miss_hats("B12") && !may_miss_hats("A"));
        assert_eq!(BARE.chars().count(), HATS.chars().count());
    }

    #[test]
    fn a_word_wins_over_what_is_almost_as_likely() {
        let letters = Letters::new().unwrap();
        let place = |letter: &str| letters.letters.iter().position(|l| *l == letter).unwrap();
        let step = |likely: &[(&str, f32)]| {
            let mut step = vec![0.0; letters.letters.len()];
            for (letter, v) in likely {
                step[place(letter)] = *v;
            }
            step
        };
        // "mèm" is a little likelier than "mềm", which is a word. A letter that goes on is one letter.
        let steps = [
            step(&[("m", 1.0)]),
            step(&[("m", 0.9), ("", 0.1)]),
            step(&[("è", 0.6), ("ề", 0.4)]),
            step(&[("", 1.0)]),
            step(&[("m", 1.0)]),
        ];
        let steps: Vec<&[f32]> = steps.iter().map(Vec::as_slice).collect();
        assert_eq!(letters.word(&steps), "mềm");
        // The same letter twice has a gap between.
        let twice = [step(&[("o", 1.0)]), step(&[("", 1.0)]), step(&[("o", 1.0)])];
        let twice: Vec<&[f32]> = twice.iter().map(Vec::as_slice).collect();
        assert_eq!(letters.word(&twice), "oo");
    }

    #[test]
    fn light_letters_on_a_dark_ground_turn_around() {
        let mut dark = Plane::new(40, 9, vec![30.0; 360]);
        for y in 0..9 {
            for x in (4..36).step_by(4) {
                dark.values[y * 40 + x] = 230.0;
            }
        }
        darken(&mut dark);
        assert!(dark.values[4 * 40 + 4] < -0.9 && dark.values[4 * 40 + 6] > 0.9);
    }
}
