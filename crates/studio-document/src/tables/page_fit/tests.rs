#![allow(clippy::unwrap_used)]

use super::{Advice, advise};
use crate::tables::text::{CODE_PAGES, CodePage};

fn in_page(label: &str, texts: &[&str]) -> Vec<Vec<u8>> {
    let page = CodePage::from_label(label).unwrap();
    texts
        .iter()
        .map(|t| page.encode_exact(t).unwrap())
        .collect()
}

fn advice(texts: &[Vec<u8>]) -> Advice {
    advise(texts.iter().map(Vec::as_slice))
}

/// The labels of each answer.
fn fits(texts: &[Vec<u8>]) -> Vec<Vec<&'static str>> {
    (advice(texts).fits.iter())
        .map(|f| f.pages.iter().map(CodePage::label).collect())
        .collect()
}

/// A few texts of a game in each page's language, with the page that must come first in the one answer.
const WRITTEN: &[(&str, &[&str])] = &[
    (
        "windows-1252",
        &[
            "Épée enchantée du Chêne",
            "Récompense de quête",
            "Araña de las montañas",
            "Poção de Cura: você não pode usá-la",
        ],
    ),
    (
        "windows-1250",
        &[
            "Miecz Ciemności",
            "Zbroja strażnika świątyni",
            "Łuk łowcy smoków",
            "Nie możesz użyć tego przedmiotu",
        ],
    ),
    (
        "windows-1251",
        &[
            "Меч Рыцаря",
            "Зелье исцеления HP +100",
            "Вы не можете использовать этот предмет.\\nНужен уровень 10",
        ],
    ),
    (
        "windows-1253",
        &[
            "Σπαθί του Ιππότη",
            "Φίλτρο θεραπείας",
            "Δεν μπορείς να το χρησιμοποιήσεις",
        ],
    ),
    (
        "windows-1254",
        &[
            "Işık Kılıcı",
            "Şövalyenin Zırhı",
            "Bu eşyayı kullanamazsın",
            "İyileştirme İksiri",
        ],
    ),
    (
        "windows-874",
        &["ดาบอัศวิน", "ยาฟื้นพลัง", "คุณไม่สามารถใช้ไอเทมนี้ได้"],
    ),
    (
        "EUC-KR",
        &[
            "기사의 검",
            "체력 회복 물약",
            "이 아이템은 사용할 수 없습니다",
            "레벨 제한 HP +100",
        ],
    ),
    (
        "Shift_JIS",
        &[
            "騎士の剣",
            "体力回復ポーション",
            "このアイテムは使用できません。",
        ],
    ),
    (
        "GBK",
        &[
            "骑士之剑",
            "生命恢复药水",
            "你不能使用这个物品，需要等级十级",
            "光明联盟的守护者",
        ],
    ),
    (
        "Big5",
        &[
            "騎士之劍",
            "生命恢復藥水",
            "你不能使用這個物品，需要等級十級",
            "光明聯盟的守護者",
        ],
    ),
];

#[test]
fn texts_of_each_pages_language_give_that_page() {
    for (label, texts) in WRITTEN {
        let found = fits(&in_page(label, texts));
        assert_eq!((found.len(), found[0][0]), (1, *label), "{found:?}");
    }
}

/// Windows-1258 writes most tones as marks of their own.
#[test]
fn vietnamese_is_told_by_its_marks() {
    let texts = [
        "Kiê\u{301}m cu\u{309}a hiê\u{323}p si\u{303}",
        "Thuô\u{301}c hô\u{300}i phu\u{323}c",
        "Đô\u{300} bảo hô\u{323}".replace('ả', "a\u{309}").leak(),
    ];
    assert_eq!(fits(&in_page("windows-1258", &texts)), [["windows-1258"]]);
}

/// German's letters have the same places in three pages: one answer, and any of them will do.
#[test]
fn pages_that_show_every_text_the_same_are_one_answer() {
    let found = fits(&in_page(
        "windows-1252",
        &["Königin", "Weißer Bär", "Schlüssel"],
    ));
    assert_eq!(found, [["windows-1252", "windows-1250", "windows-1254"]]);
}

/// Too little to tell: `ñ` is also Polish's `ń`. Both are said, each with its own pages.
#[test]
fn texts_that_fit_pages_with_other_letters_give_more_than_one_answer() {
    let found = fits(&in_page("windows-1252", &["Piñata"]));
    assert_eq!(found.len(), 2, "{found:?}");
    assert_eq!(found[0][0], "windows-1252");
    assert_eq!(found[1], ["windows-1250"]);
    // A few syllables of Korean are everyday Chinese characters too.
    let found = fits(&in_page("EUC-KR", &["기사"]));
    assert!(
        found.len() > 1 && found.concat().contains(&"EUC-KR"),
        "{found:?}"
    );
}

#[test]
fn plain_texts_and_texts_of_no_page_give_no_answer() {
    let none = advice(&[b"Sword".to_vec(), Vec::new()]);
    assert_eq!((none.texts, none.fits.len()), (0, 0));
    let junk: Vec<Vec<u8>> = (0..40u8)
        .map(|i| vec![0x80 + i, 0xFF - i, 0x81, b'a', 0x90])
        .collect();
    let found = advice(&junk);
    assert_eq!(found.texts, 40);
    assert!(found.fits.is_empty(), "{found:?}");
}

/// A text cut in the middle of a letter reads in no page: the rest still tell, and it is counted.
#[test]
fn a_few_broken_texts_do_not_hide_the_answer() {
    let (_, texts) = WRITTEN.iter().find(|(l, _)| *l == "EUC-KR").unwrap();
    let mut bytes: Vec<Vec<u8>> = in_page("EUC-KR", texts);
    bytes.extend(in_page("EUC-KR", &["빛의 연합과 분노의 동맹이 맞서는 땅"]));
    bytes.push(vec![0xB0]);
    let found = advice(&bytes);
    assert_eq!(found.fits.len(), 1, "{found:?}");
    assert_eq!(
        (found.fits[0].pages[0].label(), found.fits[0].unread),
        ("EUC-KR", 1)
    );
}

/// Sure only of one answer for enough texts that all read, whose letters were held against a language's alphabet.
#[test]
fn few_texts_unread_ones_and_pages_without_an_alphabet_are_not_sure() {
    let names = ["Weißer Bär", "Königin", "Schlüssel", "Säbel", "Dämon"];
    let mut german = in_page("windows-1252", &names);
    assert!(advice(&german).sure());
    assert!(!advice(&german[..4]).sure(), "four texts");
    german.push(b"B\xE4r\x01".to_vec());
    let found = advice(&german);
    assert_eq!((found.fits[0].unread, found.sure()), (1, false));
    let (_, texts) = WRITTEN.iter().find(|(l, _)| *l == "EUC-KR").unwrap();
    let korean = [*texts, &["빛의 연합과 분노의 동맹이 맞서는 땅"]].concat();
    let found = advice(&in_page("EUC-KR", &korean));
    assert_eq!((found.texts, found.fits.len(), found.sure()), (5, 1, false));
    assert!(!advice(&in_page("windows-1252", &["Piñata"; 1])).sure());
}

/// Texts of a page that is not offered fit another one in part only: that answer is never a sure one.
#[test]
fn texts_of_a_page_that_is_not_offered_are_never_sure() {
    let baltic = [
        "Šventasis kardas",
        "Mėlynas skydas",
        "Žalias šarvas",
        "Ugnies žiedas",
        "Senovės karžygio šalmas",
        "Svētais zobens",
        "Zaļš vairogs",
        "Šķēps",
        "Ātrās kurpes",
        "Dūmu bumba",
    ];
    let russian = [
        "Меч рыцаря",
        "Щит стража",
        "Зелье исцеления",
        "Шлем героя",
        "Кольцо огня",
        "Нужен уровень",
    ];
    let pages: [(&encoding_rs::Encoding, &[&str]); 4] = [
        (encoding_rs::WINDOWS_1257, &baltic[..5]),
        (encoding_rs::WINDOWS_1257, &baltic[5..]),
        (encoding_rs::IBM866, &russian),
        (encoding_rs::KOI8_R, &russian),
    ];
    for (page, texts) in pages {
        let bytes: Vec<Vec<u8>> = (texts.iter())
            .map(|t| page.encode(t).0.into_owned())
            .collect();
        let found = advice(&bytes);
        assert!(!found.sure(), "{}: {found:?}", page.name());
    }
    assert!(advice(&in_page("windows-1251", &russian)).sure());
}

#[test]
fn every_page_offered_is_tried() {
    let tried: Vec<&str> = WRITTEN
        .iter()
        .map(|(l, _)| *l)
        .chain(["windows-1258"])
        .collect();
    assert!(CODE_PAGES.iter().all(|(l, _)| tried.contains(l)));
}
