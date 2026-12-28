//! One line in plain letters, such as code, an address or English, read by both Windows and `letters`. Windows knows a zero
//! with a stroke and quotes, but takes "l" for "1" and puts gaps into code. `letters` tells those apart and sees every sign,
//! but writes a letter twice now and then, and looks for Vietnamese words. Together they are right far more often.

/// Signs that one of them takes for another.
const ALIKE: [&str; 3] = ["lI1|i", "0oOøØ@69e8", "'\"“”‘’*^`ˆ•-"];
/// Those that `letters` tells apart better, in sentences too.
const OWN: [&str; 2] = ["lI1|i", "0oO"];
/// What Windows makes of a zero, and what `letters` does. That may also be an "O", unless it is in a number.
const ZEROS: (&str, &str) = ("0øØ", "0@6øØ9e8");
/// Quotes that Windows reads, and what `letters` makes of them.
const QUOTES: (&str, &str) = ("'\"", "'\"“”‘’*^");
/// What each step costs on the way from one reading to the other: another sign that is alike, any other one, and one that
/// only one of them has.
const COSTS: (u32, u32, u32) = (2, 10, 8);
/// Two readings are of the same line when the way costs at most this much for each sign, in code and in sentences: Windows
/// hardly misreads words.
const MOST: (f64, f64) = (4.5, 1.5);
/// One letter in so many may be another one than those of English: Windows misread it.
const PLAIN: usize = 20;
/// These do not stand in sentences.
const CODE: &str = "/\\_=@$~{}<>|&[]";
const CODES: [&str; 4] = ["--", "::", "()", ");"];

/// Whether these are only letters that English has too. "ø" in a number is a zero.
pub(super) fn is_plain(windows: &str) -> bool {
    let signs: Vec<char> = windows.chars().collect();
    let in_number = |at: usize| {
        let around = &signs[at.saturating_sub(1)..(at + 2).min(signs.len())];
        ZEROS.0.contains(signs[at]) && around.iter().any(char::is_ascii_digit)
    };
    let letters = (0..signs.len()).filter(|&at| signs[at].is_alphabetic() && !in_number(at));
    let (all, other) = letters.fold((0, 0), |(all, other), at| {
        (all + 1, other + usize::from(!signs[at].is_ascii()))
    });
    other * PLAIN <= all
}

/// Whether this is code or an address, also in a text in Vietnamese: with accents, Windows reads other letters.
pub(super) fn is_code(windows: &str) -> bool {
    is_plain(windows) && has_code(windows)
}

fn has_code(line: &str) -> bool {
    line.contains(|c| CODE.contains(c)) || CODES.iter().any(|code| line.contains(code))
}

/// A line without its gaps, and before which of its signs they are.
struct Signs {
    signs: Vec<char>,
    gaps: Vec<bool>,
}

impl Signs {
    fn new(line: &str) -> Self {
        let (mut signs, mut gaps, mut gap) = (Vec::new(), Vec::new(), false);
        for c in line.trim().chars() {
            if c.is_whitespace() {
                gap = true;
            } else {
                signs.push(c);
                gaps.push(std::mem::take(&mut gap));
            }
        }
        Self { signs, gaps }
    }

    /// The letter at `at`, a stroke that Windows takes for a capital "I", when a word begins there that goes on with small
    /// letters. In code, where "ls" and "let" are likelier, only "If", "In" and "It" begin with that.
    fn first_letter(&self, at: usize, code: bool) -> Option<char> {
        let next = *self.signs.get(at + 1).filter(|_| !self.gaps[at + 1])?;
        let begins = (at == 0 || !self.signs[at - 1].is_alphanumeric() || self.gaps[at]) && next.is_ascii_lowercase();
        begins.then_some(if code && !"fnt".contains(next) { 'l' } else { 'I' })
    }

    fn is_between_letters(&self, at: usize) -> bool {
        let is_letter = |at: usize| self.signs.get(at).is_some_and(|sign| sign.is_alphabetic());
        at > 0 && is_letter(at - 1) && is_letter(at + 1)
    }

    /// Whether the sign at `at` is likelier than what Windows read there, in a sentence.
    fn knows_better(&self, at: usize, windows: char) -> bool {
        let sign = self.signs[at];
        OWN.iter().any(|signs| signs.contains(sign) && signs.contains(windows))
            || (sign == '.' && windows == '-')
            || (sign.is_ascii_digit() && self.is_in_number(at))
    }

    fn is_in_number(&self, at: usize) -> bool {
        let around = [at.checked_sub(1), Some(at + 1)].into_iter().flatten();
        around.filter_map(|at| self.signs.get(at)).any(char::is_ascii_digit)
    }
}

fn cost(own: char, windows: char) -> u32 {
    let alike = |signs: &&str| signs.contains(own) && signs.contains(windows);
    if own == windows {
        0
    } else if own.eq_ignore_ascii_case(&windows) || ALIKE.iter().any(alike) {
        COSTS.0
    } else {
        COSTS.1
    }
}

/// Which signs of both are the same one, in order. `None` when that costs more than `most` for each.
fn pairs(own: &[char], windows: &[char], most: f64) -> Option<Vec<(Option<usize>, Option<usize>)>> {
    let across = windows.len() + 1;
    let mut costs = vec![0; (own.len() + 1) * across];
    let one = COSTS.2;
    for i in 0..=own.len() {
        for j in 0..across {
            let before = |i: usize, j: usize| costs[i * across + j];
            costs[i * across + j] = match (i, j) {
                (0, _) => j as u32 * one,
                (_, 0) => i as u32 * one,
                _ => (before(i - 1, j - 1) + cost(own[i - 1], windows[j - 1]))
                    .min(before(i - 1, j) + one)
                    .min(before(i, j - 1) + one),
            };
        }
    }
    let (mut i, mut j) = (own.len(), windows.len());
    if f64::from(costs[i * across + j]) > most * i as f64 {
        return None;
    }
    let mut pairs = Vec::new();
    while i > 0 || j > 0 {
        let here = costs[i * across + j];
        if i > 0 && j > 0 && here == costs[(i - 1) * across + j - 1] + cost(own[i - 1], windows[j - 1]) {
            (i, j) = (i - 1, j - 1);
            pairs.push((Some(i), Some(j)));
        } else if i > 0 && here == costs[(i - 1) * across + j] + one {
            i -= 1;
            pairs.push((Some(i), None));
        } else {
            j -= 1;
            pairs.push((None, Some(j)));
        }
    }
    pairs.reverse();
    Some(pairs)
}

/// The line that `letters` read as `own` and Windows as `windows`. `None` when that is no plain line, or not the same one.
pub(super) fn blend(own: &str, windows: &str) -> Option<String> {
    if !is_plain(windows) {
        return None;
    }
    // A "|" may only be an "I".
    let code = has_code(windows) || has_code(&own.replace('|', ""));
    let (own, windows) = (Signs::new(own), Signs::new(windows));
    // Windows knows where a word ends, but also finds gaps in code and beside signs where there are none.
    let ends_word = |at: usize| {
        let before = at.checked_sub(1).map(|before| windows.signs[before]);
        !code && before.is_some_and(char::is_alphanumeric) && windows.signs[at].is_alphanumeric()
    };
    let pairs = pairs(&own.signs, &windows.signs, if code { MOST.0 } else { MOST.1 })?;
    let mut line = String::new();
    let mut gap = false;
    for (at, pair) in pairs.iter().enumerate() {
        let sign = match *pair {
            (Some(i), Some(j)) => {
                gap = windows.gaps[j] && (gap || own.gaps[i] || ends_word(j));
                Some(better(&own, i, windows.signs[j], code))
            }
            (Some(i), None) => {
                // A letter written twice stands alone between others that both have.
                let both = |pair: Option<&(_, Option<usize>)>| pair.is_none_or(|(_, windows)| windows.is_some());
                let alone = both(at.checked_sub(1).and_then(|before| pairs.get(before))) && both(pairs.get(at + 1));
                let sign = own.signs[i];
                let twice = alone && (!sign.is_ascii_punctuation() || "@*^\"".contains(sign));
                gap |= own.gaps[i];
                (!twice).then_some(sign)
            }
            // In code only the edge of a line, which may have been cut off.
            (None, Some(j)) => {
                let ends = pairs[at..].iter().all(|(own, _)| own.is_none());
                gap |= windows.gaps[j] && ends_word(j);
                Some(windows.signs[j]).filter(|sign| !code || ends && ".,;:)}]\"'".contains(*sign))
            }
            (None, None) => None,
        };
        if let Some(sign) = sign {
            if std::mem::take(&mut gap) && !line.is_empty() {
                line.push(' ');
            }
            line.push(sign);
        }
    }
    Some(line)
}

/// The sign at `at` of `own`, which Windows read as `windows`.
fn better(own: &Signs, at: usize, windows: char, code: bool) -> char {
    let sign = own.signs[at];
    if windows == 'I'
        && "l1|".contains(sign)
        && let Some(letter) = own.first_letter(at, code)
    {
        return letter;
    }
    let takes = |(theirs, ours): (&str, &str)| theirs.contains(windows) && ours.contains(sign);
    if sign == windows && !(takes(ZEROS) && own.is_in_number(at)) {
        sign
    } else if takes(ZEROS)
        || (windows == 'O' && "@6øØ".contains(sign))
        || (ZEROS.0.contains(windows) && "oO".contains(sign) && own.is_in_number(at))
    {
        '0'
    } else if takes(QUOTES)
        || (sign == '0' && windows == 'O' && own.is_between_letters(at))
        || (sign == 'O' && windows == 'Q')
        || (at == 0 && windows == '•')
        || (sign.is_ascii_digit() && windows.is_ascii_digit())
        || sign.eq_ignore_ascii_case(&windows)
        || (!code && !own.knows_better(at, windows))
        || (!sign.is_ascii() && windows.is_ascii() && !"“”".contains(sign))
    {
        windows
    } else if "“”".contains(sign) {
        '"'
    } else {
        sign
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn both_together_are_right() {
        for (own, windows, line) in [
            ("usertest_ bl32", "usertest_b132", "usertest_bl32"),
            ("Il10_O0@example.net", "IllO_OO@example.net", "Il10_O0@example.net"),
            (
                "26026-12-28 11:12:23 in 25Ø0 ms",
                "2ø26-12-28 11:12:23 in 25ø ms",
                "2026-12-28 11:12:23 in 250 ms",
            ),
            ("at 1Ø:30", "at 1Ø:30", "at 10:30"),
            ("lf you forgotit", "If you forgot it", "If you forgot it"),
            (
                "npm install §&& npm run x",
                "npm install && npm run x",
                "npm install && npm run x",
            ),
            ("\"api/v1”;", "\"api/v10;", "\"api/v1\";"),
            ("OK", "0K", "OK"),
            ("Room 1O5", "Room 105", "Room 105"),
            ("ls -la /home", "Is -la /home", "ls -la /home"),
            ("1s -la /home", "Is -la /home", "ls -la /home"),
            ("|ssue 7 is closed.", "Issue 7 is closed-", "Issue 7 is closed."),
            ("if (is0pen) { a(); }", "if (isOpen) { a(); }", "if (isOpen) { a(); }"),
            ("Total 1,008.60 USD", "Total 1,008.R0 USD", "Total 1,008.60 USD"),
            ("- First item", "• First item", "• First item"),
            (
                "Welcome to the whole Wond",
                "Welcome to the whole World",
                "Welcome to the whole World",
            ),
            ("Call 555-0113 now", "Call 5550118 now", "Call 555-0118 now"),
            (
                "QA-1101-IL costs $1,299.00",
                "QA-1101 -IL costs $1 ,299.00",
                "QA-1101-IL costs $1,299.00",
            ),
            ("cả C:/Users/dev", "cd C: /Users/dev", "cd C:/Users/dev"),
            (
                "git diff HEAD~1 | head -2@",
                "git diff HEADNI I head -20",
                "git diff HEAD~1 | head -20",
            ),
            (
                "fs.readFileSync(path, *utf8\")",
                "fs . readFi1eSync (path, 'utf8' ) ;",
                "fs.readFileSync(path, 'utf8');",
            ),
        ] {
            assert_eq!(blend(own, windows).as_deref(), Some(line));
        }
    }

    #[test]
    fn only_the_same_plain_line_is_blended() {
        assert_eq!(blend("Der große Bär", "Der große Bär"), None);
        assert_eq!(blend("Rodgrod med flode", "Rødgrød med fløde"), None);
        assert_eq!(blend("SampleB§zšF3", "am&-e"), None);
        assert_eq!(blend("Hello there", "Something else"), None);
        assert_eq!(blend("Wond", "World"), None);
        assert_eq!(blend("TinyWorld", "TinyWorId").as_deref(), Some("TinyWorld"));
        assert_eq!(blend("", ""), Some(String::new()));
        assert!(is_code("cd apps/desktop") && is_code("MAX_RETRY = 10"));
        assert!(!is_code("Sé: 00128/HD") && !is_code("Ca si (nam)") && !is_code("KY"));
    }
}
