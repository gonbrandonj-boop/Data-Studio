//! Which code page a table's texts were written in (B10). A file does not say it, so this only advises: every page is
//! tried on the texts with letters past ASCII, and a page fits when those letters are ones a language of that page
//! writes, where that language writes them. Pages that show the same letters for every text are one answer; pages that
//! fit and show other letters are more than one, and the advice says so instead of choosing.

use std::collections::BTreeSet;

use super::text::{CODE_PAGES, CodePage};

/// The letters past ASCII each language writes, in lower case, with the pages it is written in. Icelandic, whose ð, þ
/// and ý stand where Turkish has ğ, ş and ı, is left out: those letters would make Turkish fit as Western European.
const ALPHABETS: &[(&[&str], &str)] = &[
    (&["windows-1252", "windows-1254"], "äöüß"),
    (&["windows-1252", "windows-1254"], "àâæçéèêëîïôœùûüÿ"),
    (&["windows-1252", "windows-1254"], "áéíóúüñ¡¿ºª"),
    (&["windows-1252", "windows-1254"], "àèéìíîòóùú"),
    (&["windows-1252", "windows-1254"], "áâãàçéêíóôõúüºª"),
    (&["windows-1252", "windows-1254"], "åäöæøé"),
    (&["windows-1254"], "çğıöşüâîû\u{307}"),
    (&["windows-1250"], "ąćęłńóśźż"),
    (&["windows-1250"], "áčďéěíňóřšťúůýž"),
    (&["windows-1250"], "áäčďéíĺľňóôŕšťúýž"),
    (&["windows-1250"], "áéíóöőúüű"),
    (&["windows-1250"], "ăâîşţ"),
    (&["windows-1250"], "čćđšž"),
    (&["windows-1250"], "äöüß"),
    (
        &["windows-1258"],
        "àáâãèéêìíòóôùúýăđơư\u{300}\u{301}\u{303}\u{309}\u{323}",
    ),
    (&["windows-1251"], "абвгдежзийклмнопрстуфхцчшщъыьэюяё"),
    (&["windows-1251"], "абвгґдеєжзиіїйклмнопрстуфхцчшщьюя"),
    (&["windows-1253"], "αβγδεζηθικλμνξοπρσςτυφχψωάέήίόύώϊϋΐΰ"),
];

/// Signs any language's text may hold: they tell nothing about the page.
const SIGNS: &str =
    "\u{a0}‘’‚“”„…–—‹›«»°·•§©®™€№†、。，．・：；？！（）「」『』【】《》～〜★☆◆■●　";

/// A page fits when this much of the letters are one of its languages', and no other page has [`BEHIND`] more: names
/// from other languages and damaged letters take some away.
const ENOUGH: f64 = 0.5;
const BEHIND: f64 = 0.02;
/// With fewer texts than this, an answer may be chance.
const FEW: usize = 5;
/// With a smaller share of the letters, the texts may be of a page that is not offered: Lithuanian fits Turkish by 0.59.
const SURE: f64 = 0.95;
/// So many letters that nearly all are Korean syllables are Korean, though each is also a common Chinese character:
/// about four in ten of a Chinese text's characters are none.
const KOREAN: (usize, f64) = (20, 0.95);

/// An answer: the pages, in the order they are offered, that show every text the same, and how many texts do not read
/// in them.
#[derive(Debug, Clone, PartialEq)]
pub struct Fit {
    pub pages: Vec<CodePage>,
    pub unread: usize,
    /// The part of the letters past ASCII that are one language's of these pages, at best.
    pub share: f64,
}

/// What can be said of a table's texts. No text has a letter past ASCII (`texts` 0): every page shows them the same.
/// Otherwise `fits` has no answer, one, or, when the texts do not tell, more.
#[derive(Debug, Clone, PartialEq)]
pub struct Advice {
    /// The different texts with a letter past ASCII.
    pub texts: usize,
    /// In the order the pages are offered: so close to each other, how well they fit says nothing.
    pub fits: Vec<Fit>,
}

impl Advice {
    /// Whether the one answer is more than likely: enough texts, which all read in it, and letters that nearly all are
    /// in a language's alphabet, not only in their place in the page.
    pub fn sure(&self) -> bool {
        let spelled =
            |page: &CodePage| (ALPHABETS.iter()).any(|(pages, _)| pages.contains(&page.label()));
        matches!(&self.fits[..], [fit]
            if self.texts >= FEW && fit.unread == 0 && fit.share >= SURE && fit.pages.iter().any(spelled))
    }
}

/// What `texts` say of the page they were written in.
pub fn advise<'a>(texts: impl IntoIterator<Item = &'a [u8]>) -> Advice {
    let texts: BTreeSet<&[u8]> = texts.into_iter().filter(|t| !t.is_ascii()).collect();
    let mut tried: Vec<(CodePage, Score)> = (CODE_PAGES.iter())
        .filter_map(|(label, _)| CodePage::from_label(label).ok())
        .map(|page| (page, score(page, &texts)))
        .collect();
    let korean = |s: &Score| s.letters >= KOREAN.0 && s.share >= KOREAN.1;
    if tried
        .iter()
        .any(|(p, s)| p.label() == "EUC-KR" && korean(s))
    {
        tried.retain(|(p, _)| !matches!(p.label(), "GBK" | "Big5"));
    }
    let best = tried.iter().map(|(_, s)| s.share).fold(0.0, f64::max);
    tried.retain(|(_, s)| s.share >= ENOUGH && s.share >= best - BEHIND);
    let mut fits: Vec<Fit> = Vec::new();
    for (page, score) in tried.into_iter().filter(|_| !texts.is_empty()) {
        let same = |fit: &&mut Fit| {
            (texts.iter()).all(|t| fit.pages[0].decode_exact(t) == page.decode_exact(t))
        };
        match fits.iter_mut().find(same) {
            Some(fit) => {
                fit.pages.push(page);
                fit.share = fit.share.max(score.share);
            }
            None => fits.push(Fit {
                pages: vec![page],
                unread: score.unread,
                share: score.share,
            }),
        }
    }
    Advice {
        texts: texts.len(),
        fits,
    }
}

struct Score {
    /// The part of the letters past ASCII that are one language's, where it writes them; 1 when there is none.
    share: f64,
    letters: usize,
    unread: usize,
}

fn score(page: CodePage, texts: &BTreeSet<&[u8]>) -> Score {
    let alphabets: Vec<&str> = (ALPHABETS.iter())
        .filter(|(pages, _)| pages.contains(&page.label()))
        .map(|(_, letters)| *letters)
        .collect();
    // A page without alphabets has one, told by its letters' place in the page.
    let mut good = vec![0usize; alphabets.len().max(1)];
    let (mut letters, mut unread) = (0, 0);
    for text in texts {
        let Some(shown) = page.decode_exact(text) else {
            unread += 1;
            letters += text.iter().filter(|b| !b.is_ascii()).count();
            continue;
        };
        let shown: Vec<char> = shown.chars().collect();
        for (i, &c) in shown.iter().enumerate() {
            if c.is_ascii() || SIGNS.contains(c) {
                continue;
            }
            letters += 1;
            if misplaced(&shown, i) {
                continue;
            }
            if alphabets.is_empty() {
                good[0] += usize::from(common(page, c));
            }
            for (n, alphabet) in good.iter_mut().zip(&alphabets) {
                *n += usize::from(
                    c.to_lowercase()
                        .all(|l| l.is_ascii() || alphabet.contains(l)),
                );
            }
        }
    }
    let best = good.into_iter().max().unwrap_or(0);
    Score {
        share: if letters == 0 {
            1.0
        } else {
            best as f64 / letters as f64
        },
        letters,
        unread,
    }
}

/// Whether the letter at `i` stands where no language puts it: a capital behind a small letter, a letter of another
/// script inside a Latin word, a Thai or Vietnamese mark on nothing.
fn misplaced(text: &[char], i: usize) -> bool {
    let c = text[i];
    let before = i.checked_sub(1).map(|b| text[b]);
    let latin = |at: Option<char>| at.is_some_and(|a| a.is_ascii_alphabetic());
    // A line break typed as `\n` ends no word.
    let typed = i >= 2 && text[i - 2] == '\\';
    let own = u32::from(c) < 0x250 || ('\u{300}'..='\u{36f}').contains(&c);
    match c {
        '\u{300}'..='\u{36f}' => {
            !before.is_some_and(|b| b.to_lowercase().all(|b| "aeiouyăâêôơư".contains(b)))
        }
        '\u{e31}' | '\u{e34}'..='\u{e3a}' | '\u{e47}'..='\u{e4e}' => {
            !before.is_some_and(|b| ('\u{e01}'..='\u{e4e}').contains(&b))
        }
        _ if c.is_uppercase() && before.is_some_and(char::is_lowercase) && !typed => true,
        _ => !own && ((latin(before) && !typed) || latin(text.get(i + 1).copied())),
    }
}

/// Whether `c` is in the part of a page without a short alphabet where its everyday letters are: the syllables of the
/// Korean standard, the first level of the Chinese ones, the kana and first kanji level of the Japanese.
fn common(page: CodePage, c: char) -> bool {
    let bytes = page
        .encode_exact(c.encode_utf8(&mut [0; 4]))
        .unwrap_or_default();
    matches!(
        (page.label(), &bytes[..]),
        ("windows-874", [_])
            | ("EUC-KR", [0xB0..=0xC8, 0xA1..=0xFF])
            | ("GBK", [0xB0..=0xD7, 0xA1..=0xFF])
            | ("Big5", [0xA4..=0xC6, _])
            | ("Shift_JIS", [0x82 | 0x83 | 0x88..=0x98, _])
    )
}

#[cfg(test)]
mod tests;
