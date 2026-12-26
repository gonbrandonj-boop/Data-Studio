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
        // UTF-8 is told by its bytes, in a test of its own.
        .chain(["windows-1258", "UTF-8"])
        .collect();
    assert!(CODE_PAGES.iter().all(|(l, _)| tried.contains(l)));
}

/// More of a game's texts in the languages whose page is told by its letters' place alone, as many as a table holds
/// at the least: names with second-level characters, full-width digits, the long vowel mark.
const PLACED: &[(&str, &[&str])] = &[
    (
        "GBK",
        &[
            "全能恢复药水（２５５）",
            "骑士之剑",
            "守护者的铠甲",
            "精钢长戟",
            "猎人的弩",
            "刺客匕首",
            "翡翠手镯",
            "使用后三十分钟内提高移动速度，死亡后效果消失。",
            "仓库扩展卷轴",
            "小型复活符石",
        ],
    ),
    (
        "Big5",
        &[
            "全能恢復藥水",
            "騎士之劍",
            "守護者的鎧甲",
            "精鋼長戟",
            "獵人的弩",
            "刺客匕首",
            "翡翠手鐲",
            "使用後三十分鐘內提高移動速度，死亡後效果消失。",
            "倉庫擴展卷軸",
            "小型復活符石",
        ],
    ),
    (
        "EUC-KR",
        &[
            "기사의 검",
            "체력 회복 물약",
            "이 아이템은 사용할 수 없습니다",
            "수호자의 갑옷",
            "사냥꾼의 석궁",
            "사용 후 삼십 분 동안 이동 속도가 증가합니다",
            "창고 확장 주문서",
            "작은 부활의 돌",
        ],
    ),
    (
        "Shift_JIS",
        &[
            "騎士の剣",
            "体力回復ポーション",
            "このアイテムは使用できません。",
            "守護者の鎧",
            "ハンターのクロスボウ",
            "使用後三十分間、移動速度が上昇します。",
            "倉庫拡張スクロール",
            "小さな復活の石",
        ],
    ),
    (
        "windows-874",
        &[
            "ดาบอัศวิน",
            "ยาฟื้นพลัง",
            "คุณไม่สามารถใช้ไอเทมนี้ได้",
            "เกราะผู้พิทักษ์",
            "หน้าไม้นักล่า",
            "เพิ่มความเร็วในการเคลื่อนที่สามสิบนาที",
            "ม้วนคัมภีร์ขยายคลัง",
            "หินคืนชีพขนาดเล็ก",
        ],
    ),
];

fn settled(texts: &[Vec<u8>]) -> Option<&'static str> {
    advice(texts).settled().map(|page| page.label())
}

#[test]
fn a_table_of_one_language_settles_on_its_page() {
    for (label, texts) in PLACED {
        let found = advice(&in_page(label, texts));
        assert_eq!(
            found.settled().map(|p| p.label()),
            Some(*label),
            "{found:?}"
        );
    }
    let spelled: [(&str, &[&str]); 4] = [
        (
            "windows-1251",
            &[
                "Меч рыцаря",
                "Щит стража",
                "Зелье исцеления",
                "Шлем героя",
                "Кольцо огня",
                "Нужен уровень",
            ],
        ),
        (
            "windows-1250",
            &[
                "Miecz rycerza światła",
                "Tarcza strażnika",
                "Mikstura życia",
                "Hełm bohatera",
                "Pierścień ognia",
                "Łuk myśliwego",
            ],
        ),
        (
            "windows-1254",
            &[
                "Işık Kılıcı",
                "Şövalyenin Zırhı",
                "Bu eşyayı kullanamazsın",
                "İyileştirme İksiri",
                "Avcının Yayı",
                "Ateş Yüzüğü",
            ],
        ),
        (
            "windows-1252",
            &["Weißer Bär", "Königin", "Schlüssel", "Säbel", "Dämon"],
        ),
    ];
    for (label, texts) in spelled {
        assert_eq!(settled(&in_page(label, texts)), Some(label));
    }
}

/// Names in plain letters among them say nothing, and are no reason to leave the page.
#[test]
fn plain_names_among_a_languages_texts_change_nothing() {
    let (_, chinese) = PLACED[0];
    let mut texts = in_page("GBK", chinese);
    texts.extend([b"Short Sword".to_vec(), b"HP +100".to_vec()]);
    assert_eq!(settled(&texts), Some("GBK"));
}

#[test]
fn too_little_or_a_text_that_does_not_read_settles_nothing() {
    for (label, texts) in PLACED {
        let all = in_page(label, texts);
        assert_eq!(settled(&all[..2]), None, "{label}: two texts");
        // A text with a byte that is a letter in no page.
        let mut cut = all.clone();
        cut.push([&all[0][..], b"\x01"].concat());
        assert_eq!(settled(&cut), None, "{label}: a text that does not read");
    }
    assert_eq!(settled(&[]), None);
    assert_eq!(settled(&[b"Short Sword".to_vec()]), None);
}

/// A table whose texts are of two pages fits neither wholly: it keeps the page it has.
#[test]
fn texts_of_two_languages_settle_nothing() {
    let (_, chinese) = PLACED[0];
    let (_, korean) = PLACED[2];
    let mixed = [in_page("GBK", chinese), in_page("EUC-KR", korean)].concat();
    assert_eq!(settled(&mixed), None);
    let russian = ["Меч рыцаря", "Щит стража", "Зелье исцеления", "Шлем героя"];
    let german = ["Weißer Bär", "Königin", "Schlüssel", "Säbel"];
    let mixed = [
        in_page("windows-1251", &russian),
        in_page("windows-1252", &german),
    ]
    .concat();
    assert_eq!(settled(&mixed), None);
}

/// Texts of a page, or a form of Unicode, that is not offered: they fit an offered page in part at best, and that
/// must never be taken for the table's own.
#[test]
fn texts_of_a_page_that_is_not_offered_settle_nothing() {
    let hebrew = [
        "חרב האביר",
        "מגן השומר",
        "שיקוי ריפוי",
        "קסדת הגיבור",
        "טבעת האש",
        "קשת הצייד",
        "אינך יכול להשתמש בפריט הזה",
    ];
    let arabic = [
        "سيف الفارس",
        "درع الحارس",
        "جرعة الشفاء",
        "خوذة البطل",
        "خاتم النار",
        "قوس الصياد",
        "لا يمكنك استخدام هذا العنصر",
    ];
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
        "Вы не можете использовать этот предмет",
    ];
    let french = [
        "Épée enchantée du Chêne",
        "Bouclier doré",
        "Potion de guérison",
        "Heaume du héros",
        "Anneau de flammes sacrées",
        "Arc du chasseur aguerri",
    ];
    let (_, chinese) = PLACED[0];
    let (_, japanese) = PLACED[3];
    let (_, korean) = PLACED[2];
    let pages: [(&encoding_rs::Encoding, &[&str]); 6] = [
        (encoding_rs::WINDOWS_1255, &hebrew),
        (encoding_rs::WINDOWS_1256, &arabic),
        (encoding_rs::WINDOWS_1257, &baltic),
        (encoding_rs::IBM866, &russian),
        (encoding_rs::KOI8_R, &russian),
        (encoding_rs::EUC_JP, japanese),
    ];
    // UTF-8 is offered now (the owner's request names it among the pages to compare): five texts or more that all
    // are well formed in it settle it, whatever their language; fewer make it one more answer and settle nothing.
    let utf8: [&[&str]; 4] = [&french, &russian, chinese, korean];
    for texts in utf8 {
        let bytes: Vec<Vec<u8>> = texts.iter().map(|t| t.as_bytes().to_vec()).collect();
        let found = advice(&bytes);
        assert_eq!(found.settled().map(|p| p.label()), Some("UTF-8"));
        assert_eq!(found.fits.len(), 1, "{found:?}");
        let few = advice(&bytes[..4]);
        assert_eq!(few.settled(), None, "{few:?}");
        assert!(few.fits.iter().any(|f| f.pages[0].label() == "UTF-8"));
    }
    // Texts written in another page are never taken for UTF-8.
    for (label, texts) in WRITTEN.iter().chain(PLACED) {
        let found = advice(&in_page(label, texts));
        let named = |f: &super::Fit| f.pages.iter().any(|p| p.label() == "UTF-8");
        assert!(!found.fits.iter().any(named), "{label}: {found:?}");
    }
    for (page, texts) in pages {
        let bytes: Vec<Vec<u8>> = (texts.iter())
            .map(|t| page.encode(t).0.into_owned())
            .collect();
        let found = advice(&bytes);
        assert_eq!(
            found.settled().map(|p| p.label()),
            None,
            "{}: {found:?}",
            page.name()
        );
    }
}

/// The page that is settled shows every text as it was written.
#[test]
fn the_settled_page_reads_every_text_as_it_was_written() {
    for (label, texts) in PLACED {
        let bytes = in_page(label, texts);
        let page = advice(&bytes).settled().unwrap();
        for (text, stored) in texts.iter().zip(&bytes) {
            assert_eq!(page.decode_exact(stored).as_deref(), Some(*text));
        }
    }
}

/// A large table has a few records of bytes no page shows: one in a hundred does not unsettle it, more do.
#[test]
fn a_few_unread_texts_in_a_large_table_do_not_unsettle_it() {
    let (_, chinese) = PLACED[0];
    let numbered = |n: usize| -> Vec<String> {
        (0..n)
            .map(|i| format!("{}{i}", chinese[i % chinese.len()]))
            .collect()
    };
    let table = |n: usize, broken: usize| -> Vec<Vec<u8>> {
        let names = numbered(n);
        let names: Vec<&str> = names.iter().map(String::as_str).collect();
        let mut texts = in_page("GBK", &names);
        texts.extend((0..broken).map(|i| format!("\u{1}{i}\u{80}").into_bytes()));
        texts
    };
    assert_eq!(settled(&table(300, 3)), Some("GBK"));
    assert_eq!(settled(&table(300, 4)), None);
    assert_eq!(settled(&table(50, 1)), None);
}

/// A table has one page. One mostly of one language with some rows left in another (a client translated in part) takes
/// the page of most of its letters, and the left rows are then shown in that page's letters; mixed evenly it settles
/// nothing. Korean syllables are common Chinese characters too, so the left rows cannot be told apart and are not
/// marked: a limit that is written down (ADR-15).
#[test]
fn a_table_mostly_of_one_language_takes_its_page_and_an_even_mix_takes_none() {
    let (_, chinese) = PLACED[0];
    let (_, korean) = PLACED[2];
    let mixed =
        |left: usize| [in_page("GBK", chinese), in_page("EUC-KR", &korean[..left])].concat();
    assert_eq!(settled(&mixed(1)), Some("GBK"), "one row in ten");
    assert_eq!(settled(&mixed(3)), Some("GBK"), "a quarter of the letters");
    assert_eq!(settled(&mixed(korean.len())), None, "half and half");
    let mostly_korean = [in_page("EUC-KR", korean), in_page("GBK", &chinese[..1])].concat();
    assert_ne!(settled(&mostly_korean), Some("GBK"));
}

/// Signs every Western page has in one place tell no language, however many texts end in one.
#[test]
fn texts_with_signs_and_no_letters_settle_nothing() {
    let texts: Vec<Vec<u8>> = (1..=8)
        .map(|n| [format!("Potion {n}").as_bytes(), &[0x99][..]].concat())
        .collect();
    assert_eq!(advice(&texts).fits.len(), 1);
    assert_eq!(settled(&texts), None);
}

/// Rows left in another language are counted beside the one answer, which stays: a Korean name of everyday syllables in
/// a Chinese table, a Chinese name in a Korean one, a Korean name among French ones. A table of one language counts
/// none, whichever it is.
#[test]
fn rows_left_in_another_language_are_counted_and_a_table_of_one_language_counts_none() {
    for (label, texts) in WRITTEN.iter().chain(PLACED) {
        let found = advice(&in_page(label, texts));
        assert_eq!(found.foreign, 0, "{label}: {found:?}");
    }
    let (_, chinese) = PLACED[0];
    let (_, korean) = PLACED[2];
    let (_, french) = WRITTEN[0];
    let mixed = [in_page("GBK", chinese), in_page("EUC-KR", &["기사의 검"])].concat();
    let found = advice(&mixed);
    assert_eq!((settled(&mixed), found.foreign), (Some("GBK"), 1));
    let mixed = [in_page("EUC-KR", korean), in_page("GBK", &["守护者的铠甲"])].concat();
    let found = advice(&mixed);
    assert_eq!((settled(&mixed), found.foreign), (Some("EUC-KR"), 1));
    let mixed = [
        in_page("windows-1252", french),
        in_page("EUC-KR", &["기사의 검"]),
    ]
    .concat();
    assert_eq!(advice(&mixed).foreign, 1, "{:?}", advice(&mixed));
    // A short one cannot be told, and is not counted: one syllable is one common Chinese character.
    let mixed = [in_page("GBK", chinese), in_page("EUC-KR", &["검"])].concat();
    assert_eq!(advice(&mixed).foreign, 0);
}

/// A field of so many bytes cuts a long UTF-8 text inside its last letter. That text is UTF-8 all the same: it has
/// whole letters before the cut, and what is left of the last one is the start of a letter. It does not stop a table
/// of UTF-8 from being told as one, and is counted among the texts that do not read whole.
#[test]
fn a_utf_8_text_cut_inside_its_last_letter_does_not_hide_utf_8() {
    let (_, chinese) = PLACED[0];
    let mut bytes: Vec<Vec<u8>> = chinese.iter().map(|t| t.as_bytes().to_vec()).collect();
    assert!(bytes.len() > 5);
    // Cut as a 50-byte name field cuts it: one byte and two bytes of a three-byte letter are left.
    for (at, left) in [(0, 1), (1, 2)] {
        let text = &mut bytes[at];
        let whole = text.len();
        text.truncate(whole - (3 - left));
        assert!(std::str::from_utf8(text).is_err());
    }
    let found = advice(&bytes);
    assert_eq!(
        found.settled().map(|p| p.label()),
        Some("UTF-8"),
        "{found:?}"
    );
    assert_eq!((found.fits.len(), found.fits[0].unread), (1, 2));
    // A text of another page that only ends in a byte that could start a UTF-8 letter is not UTF-8: it has no whole
    // letter of it. Five French names that end in é stay French.
    let french: Vec<Vec<u8>> =
        in_page("windows-1252", &["café", "thé", "épée", "blé", "pré", "dé"]);
    let found = advice(&french);
    let named = |f: &super::Fit| f.pages.iter().any(|p| p.label() == "UTF-8");
    assert!(!found.fits.iter().any(named), "{found:?}");
    // And a text cut anywhere else, or with a wrong byte inside, is not UTF-8.
    let mut broken: Vec<Vec<u8>> = chinese.iter().map(|t| t.as_bytes().to_vec()).collect();
    broken[0].remove(1);
    let found = advice(&broken);
    assert!(!found.fits.iter().any(named), "{found:?}");
}
