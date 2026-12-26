//! Which code page a table's texts were written in (B10). A file does not say it, so this only advises: every page is
//! tried on the texts with letters past ASCII, and a page fits when those letters are ones a language of that page
//! writes, where that language writes them. Pages that show the same letters for every text are one answer; pages that
//! fit and show other letters are more than one, and the advice says so instead of choosing.
//!
//! A table that opens with no page chosen for it takes the advice's page only when it is [`Advice::settled`]: one
//! answer, every text read, and enough letters that are a language's own. Anything less leaves the page as it was and is
//! said beside the table, so a guess is never shown as the file's own letters.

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
/// With fewer texts than this, or fewer letters past ASCII in them, an answer may be chance.
const FEW: usize = 5;
/// With a smaller share of the letters, the texts may be of a page that is not offered: Lithuanian fits Turkish by 0.59.
const SURE: f64 = 0.95;
/// So many letters that nearly all are Korean syllables are Korean, though each is also a common Chinese character:
/// about four in ten of a Chinese text's characters are none.
const KOREAN: (usize, f64) = (20, 0.95);
/// A page told by its letters' place alone (Thai, Korean, Japanese, Chinese) is settled by this many letters, this much
/// of them in that place, and every page that shows other letters this far behind: a table's Chinese has characters of
/// the second level, and a table of another page read as one of these fits it only in part.
const PLACED_MANY: usize = 40;
const PLACED: f64 = 0.85;
const AHEAD: f64 = 0.2;
/// A table settles though one text in this many does not read: a large table has a few records of leftover or damaged
/// bytes, which no page shows. They stay as they are, shown as their bytes.
const UNREAD_IN: usize = 100;
/// The part of a Thai text's letters that are consonants, and of a Japanese one's that are kana, at the least: a text
/// of a page that is not offered can fill the rest of those pages' places (Hebrew stands where Thai has its vowels and
/// digits), and never these.
const THAI_CONSONANTS: f64 = 0.3;
const KANA: f64 = 0.1;

/// An answer: the pages, in the order they are offered, that show every text the same, and how many texts do not read
/// in them.
#[derive(Debug, Clone, PartialEq)]
pub struct Fit {
    pub pages: Vec<CodePage>,
    pub unread: usize,
    /// The part of the letters past ASCII that are one language's of these pages, at best.
    pub share: f64,
    /// The letters past ASCII, signs left out.
    pub letters: usize,
    /// Those of them a text of the first page's language cannot be without ([`THAI_CONSONANTS`], [`KANA`]).
    pub telling: usize,
}

/// What can be said of a table's texts. No text has a letter past ASCII (`texts` 0): every page shows them the same.
/// Otherwise `fits` has no answer, one, or, when the texts do not tell, more.
#[derive(Debug, Clone, PartialEq)]
pub struct Advice {
    /// The different texts with a letter past ASCII.
    pub texts: usize,
    /// In the order the pages are offered: so close to each other, how well they fit says nothing.
    pub fits: Vec<Fit>,
    /// How far behind the first answer the best page that shows other letters is; 1 when there is none.
    pub ahead: f64,
    /// With one answer: the texts that look written in another page than it ([`foreign`]), rows left in another
    /// language. The answer stays; a table that takes it says that some of its texts may be shown wrong.
    pub foreign: usize,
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

    /// The page a table takes by itself when none was chosen for it: the first page of the one answer, when the texts
    /// are enough, all but one in [`UNREAD_IN`] read, and their letters are a language's own. For a page with an
    /// alphabet that is [`SURE`] of them held against it, as [`Advice::sure`] asks; for a page told by its letters'
    /// place alone, [`PLACED_MANY`] letters with [`PLACED`] of them in place, every other reading [`AHEAD`] behind, and
    /// the letters its language cannot be without. `None` leaves the page as it is.
    pub fn settled(&self) -> Option<CodePage> {
        let [fit] = &self.fits[..] else { return None };
        let page = *fit.pages.first()?;
        // Signs alone ("™", "…") are the same in many pages and are no language's: they settle nothing.
        if self.texts < FEW || fit.letters < FEW {
            return None;
        }
        // UTF-8 is an answer only when every text is well formed in it, or cut inside its last letter
        // ([`well_formed`]): that is told by the bytes, not by which letters they are. Enough of the texts must be
        // whole; those cut at their end are the ones counted as unread.
        if page.label() == UTF_8 {
            return (self.texts - fit.unread >= FEW).then_some(page);
        }
        if !self.read_in(fit) {
            return None;
        }
        let spelled = (ALPHABETS.iter()).any(|(pages, _)| pages.contains(&page.label()));
        let part = |n: usize| n as f64 / fit.letters.max(1) as f64;
        let own = match page.label() {
            _ if spelled => return (fit.share >= SURE).then_some(page),
            "windows-874" => part(fit.telling) >= THAI_CONSONANTS,
            "Shift_JIS" => part(fit.telling) >= KANA,
            _ => true,
        };
        let placed = fit.letters >= PLACED_MANY && fit.share >= PLACED && self.ahead >= AHEAD;
        (own && placed).then_some(page)
    }
}

impl Advice {
    /// Whether no more of the texts than a few of a large table ([`UNREAD_IN`]) do not read in `fit`'s pages.
    fn read_in(&self, fit: &Fit) -> bool {
        fit.unread * UNREAD_IN <= self.texts
    }

    /// Whether `page` is an answer in which the texts read, but for a few of a large table.
    pub fn reads(&self, page: CodePage) -> bool {
        let mut fits = self.fits.iter().filter(|f| f.pages.contains(&page));
        fits.any(|f| self.read_in(f))
    }
}

/// What `texts` say of the page they were written in.
pub fn advise<'a>(texts: impl IntoIterator<Item = &'a [u8]>) -> Advice {
    let texts: BTreeSet<&[u8]> = texts.into_iter().filter(|t| !t.is_ascii()).collect();
    let utf8 = well_formed(&texts);
    // Enough texts that all are well-formed UTF-8 were written in it: bytes of another page are that by chance in a
    // text or two, never in every one of five. No other page is an answer then. A text cut inside its last letter is
    // not one of the five.
    if let Some(fit) = (utf8.clone()).filter(|fit| texts.len() - fit.unread >= FEW) {
        return Advice {
            texts: texts.len(),
            fits: vec![fit],
            ahead: 1.0,
            foreign: 0,
        };
    }
    let mut tried: Vec<(CodePage, Score)> = (CODE_PAGES.iter())
        .filter(|(label, _)| *label != UTF_8)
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
    let shares: Vec<(CodePage, f64)> = tried.iter().map(|(p, s)| (*p, s.share)).collect();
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
                letters: score.letters,
                telling: score.telling,
            }),
        }
    }
    // The best of the pages that show a text otherwise than the first answer does.
    let ahead = fits.first().map_or(1.0, |first| {
        let other = |page: &CodePage| {
            !first.pages.contains(page)
                && (texts.iter()).any(|t| first.pages[0].decode_exact(t) != page.decode_exact(t))
        };
        let behind = (shares.iter())
            .filter(|(page, _)| other(page))
            .map(|(_, share)| *share)
            .fold(0.0, f64::max);
        first.share - behind
    });
    // Too few texts to settle it, all well formed in UTF-8: one more answer, for the user to look at.
    fits.extend(utf8);
    let foreign = match &fits[..] {
        [fit] => foreign(fit.pages[0], &texts),
        _ => 0,
    };
    Advice {
        texts: texts.len(),
        fits,
        ahead,
        foreign,
    }
}

/// UTF-8's label among the pages offered.
const UTF_8: &str = "UTF-8";

/// UTF-8 as an answer: when there are texts and every one of them is well formed in it, or is so but for a last
/// letter cut off at its end ([`cut_at_end`]). A text cut so does not read whole, and is counted in [`Fit::unread`]:
/// it is shown as its bytes.
fn well_formed(texts: &BTreeSet<&[u8]>) -> Option<Fit> {
    let page = CodePage::from_label(UTF_8).ok()?;
    let (mut letters, mut cut) = (0, 0);
    for text in texts {
        let shown = match page.decode_exact(text) {
            Some(shown) => shown,
            None => {
                cut += 1;
                cut_at_end(text)?
            }
        };
        let letter = |c: &char| !c.is_ascii() && !SIGNS.contains(*c) && !wide_form(*c);
        letters += shown.chars().filter(letter).count();
    }
    (!texts.is_empty()).then(|| Fit {
        pages: vec![page],
        unread: cut,
        share: 1.0,
        letters,
        telling: 0,
    })
}

/// What `text` reads as in UTF-8 before a last letter that is cut off at its end: a field of so many bytes cuts a long
/// text there, inside a letter of two bytes or more. `None` for a text with any other fault, and for one with no whole
/// letter past ASCII before the cut: a text of another page that only ends in a byte that could start a letter
/// (`café` in Western European) is no UTF-8.
fn cut_at_end(text: &[u8]) -> Option<String> {
    let fault = std::str::from_utf8(text).err()?;
    // A fault with a length is a wrong byte; without one, the text ended inside a letter.
    if fault.error_len().is_some() {
        return None;
    }
    let whole = std::str::from_utf8(&text[..fault.valid_up_to()]).ok()?;
    (!whole.is_ascii()).then(|| whole.to_owned())
}

/// The Korean syllables a Korean text is mostly made of (its endings, particles and a game's everyday words). In a
/// Chinese page each is a common character too, so a Korean text reads there, as nonsense: only these tell it.
const KOREAN_COMMON: &str = "이다의는에을하가고한지로서를은사기도리아시인대어자수있나스으니라해그전정제부주게보장원과상일소동신공와성\
     구여면만물화용들적오우약력속마석검복무호비방문조산미치트드유계개르재선체회습합됩요없않된할본경금템관명터반중분발강히러간내세진모바영래불단안저거위타";

/// So many letters of a text, and so much of them [`KOREAN_COMMON`], make it Korean in a table of a Chinese page.
const KOREAN_TEXT: (usize, f64) = (3, 0.75);
/// So many letters a text needs to be taken for one of a page with an alphabet, which reads nearly any bytes; every
/// one of them must be a letter of one language of that page, where it writes it.
const SPELLED_TEXT: usize = 6;
/// So many letters, and so much of them the page's common ones, a text needs to be taken for one of a page told by its
/// letters' place.
const PLACED_TEXT: (usize, f64) = (3, 0.8);
/// So much more of a text's letters the other page must read as its language's than the table's page does.
const BETTER: f64 = 0.3;

/// How many of `texts` look written in another page than `page`, the one answer of the whole: rows left in another
/// language. A text counts when
///
/// - `page` does not read it, or reads less of its letters as its own language's than another page does by [`BETTER`],
///   and that other page reads it whole: a page told by its letters' place (Korean, Chinese, Japanese with a kana) by
///   [`PLACED_TEXT`], a page with an alphabet by [`SPELLED_TEXT`]. Thai is never the other page: it has a letter for
///   nearly every byte.
/// - or `page` is a Chinese one, where a Korean text reads as common characters: it has [`KOREAN_TEXT`] letters, all of
///   them Korean syllables and that part of them [`KOREAN_COMMON`].
///
/// A count of none does not say there is no such text: a short one cannot be told.
fn foreign(page: CodePage, texts: &BTreeSet<&[u8]>) -> usize {
    let others: Vec<CodePage> = (CODE_PAGES.iter())
        .filter(|(label, _)| !matches!(*label, UTF_8 | "windows-874"))
        .filter_map(|(label, _)| CodePage::from_label(label).ok())
        .filter(|other| *other != page)
        .collect();
    let spelled = |p: CodePage| (ALPHABETS.iter()).any(|(pages, _)| pages.contains(&p.label()));
    let korean = CodePage::from_label("EUC-KR").ok();
    let chinese = matches!(page.label(), "GBK" | "Big5");
    let one = |text: &[u8]| -> bool {
        let alone = BTreeSet::from([text]);
        let own = score(page, &alone);
        let whole = own.unread == 0 && own.share >= 1.0;
        if whole {
            // A Korean text in a Chinese table.
            return chinese
                && korean.is_some_and(|korean| {
                    let Some(shown) = korean.decode_exact(text) else {
                        return false;
                    };
                    let letters: Vec<char> = (shown.chars())
                        .filter(|c| !c.is_ascii() && !SIGNS.contains(*c) && !wide_form(*c))
                        .collect();
                    let known = (letters.iter()).filter(|c| KOREAN_COMMON.contains(**c));
                    letters.len() >= KOREAN_TEXT.0
                        && letters.iter().all(|c| common(korean, *c))
                        && known.count() as f64 >= KOREAN_TEXT.1 * letters.len() as f64
                });
        }
        others.iter().any(|&other| {
            let there = score(other, &alone);
            let better = own.unread > 0 || there.share >= own.share + BETTER;
            let enough = match spelled(other) {
                true => there.letters >= SPELLED_TEXT && there.share >= 1.0,
                false => {
                    there.letters >= PLACED_TEXT.0
                        && there.share >= PLACED_TEXT.1
                        && (other.label() != "Shift_JIS" || there.telling > 0)
                }
            };
            there.unread == 0 && better && enough
        })
    };
    texts.iter().filter(|text| one(text)).count()
}

struct Score {
    /// The part of the letters past ASCII that are one language's, where it writes them; 1 when there is none.
    share: f64,
    letters: usize,
    unread: usize,
    /// The letters a text of the page's language cannot be without ([`Fit::telling`]).
    telling: usize,
}

fn score(page: CodePage, texts: &BTreeSet<&[u8]>) -> Score {
    let alphabets: Vec<&str> = (ALPHABETS.iter())
        .filter(|(pages, _)| pages.contains(&page.label()))
        .map(|(_, letters)| *letters)
        .collect();
    // A page without alphabets has one, told by its letters' place in the page.
    let mut good = vec![0usize; alphabets.len().max(1)];
    let (mut letters, mut unread, mut telling) = (0, 0, 0);
    for text in texts {
        let Some(shown) = page.decode_exact(text) else {
            unread += 1;
            letters += text.iter().filter(|b| !b.is_ascii()).count();
            continue;
        };
        let shown: Vec<char> = shown.chars().collect();
        for (i, &c) in shown.iter().enumerate() {
            if c.is_ascii() || SIGNS.contains(c) || wide_form(c) {
                continue;
            }
            letters += 1;
            telling += usize::from(tells(page, c));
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
        telling,
    }
}

/// A full-width form of an ASCII sign, digit or letter, which every East Asian page has: it tells nothing of the page.
fn wide_form(c: char) -> bool {
    ('\u{ff01}'..='\u{ff5e}').contains(&c)
}

/// Whether `c` is a letter a text of the page's language cannot be without: a Thai consonant, a Japanese kana.
fn tells(page: CodePage, c: char) -> bool {
    match page.label() {
        "windows-874" => ('\u{e01}'..='\u{e2e}').contains(&c),
        "Shift_JIS" => ('\u{3041}'..='\u{30ff}').contains(&c),
        _ => false,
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
            // The long vowel mark and the mark that repeats a kanji are in the row of signs.
            | ("Shift_JIS", [0x82 | 0x83 | 0x88..=0x98, _] | [0x81, 0x5B | 0x58])
    )
}

#[cfg(test)]
mod tests;
