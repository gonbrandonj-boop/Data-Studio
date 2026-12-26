//! Acceptance: every old table that holds text, written by a client of one language, tells its own code page.
//! The file is read in Windows-1252, which keeps every byte; its texts settle one page ([`page_fit::Advice::settled`]);
//! read again in that page it shows every text as it was written and saves as the same bytes. One case per file format
//! and language, and the cases where no page may be chosen for the user.

use super::pages::{ep8_pair_of, files_of, open_in, saved};
use super::*;
use crate::sdata::ep8_file::Ep8Format;
use crate::tables::page_fit;

/// A game's texts in each language a page is offered for: names, a label, a sentence.
const LANGUAGES: &[(&str, &[&str])] = &[
    (
        "GBK",
        &[
            "全能恢复药水",
            "骑士之剑",
            "守护者的铠甲",
            "精钢长戟",
            "猎人的弩",
            "刺客匕首",
            "翡翠手镯",
            "使用后三十分钟内提高移动速度。",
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
            "使用後三十分鐘內提高移動速度。",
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
            "사용 후 이동 속도가 증가합니다",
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
            "使用後、移動速度が上昇します。",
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
            "เพิ่มความเร็วในการเคลื่อนที่",
            "ม้วนคัมภีร์ขยายคลัง",
            "หินคืนชีพขนาดเล็ก",
        ],
    ),
    (
        "windows-1251",
        &[
            "Меч рыцаря",
            "Щит стража",
            "Зелье исцеления",
            "Шлем героя",
            "Кольцо огня",
            "Нужен уровень",
            "Лук охотника",
            "Камень воскрешения",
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
            "Kamień wskrzeszenia",
            "Zwój powiększenia",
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
            "Diriliş Taşı",
            "Depo Genişletme Parşömeni",
        ],
    ),
    (
        "windows-1252",
        &[
            "Weißer Bär",
            "Königin der Nacht",
            "Schlüssel",
            "Säbel des Jägers",
            "Dämon",
            "Rüstung des Wächters",
            "Größerer Heiltrank",
            "Épée du Chêne",
        ],
    ),
];

fn page(label: &str) -> CodePage {
    CodePage::from_label(label).unwrap()
}

fn stored(label: &str, texts: &[&str]) -> Vec<Vec<u8>> {
    (texts.iter())
        .map(|t| page(label).encode_exact(t).unwrap())
        .collect()
}

/// The page the texts of `s`, read in Windows-1252, settle.
fn told(s: &Session) -> Option<&'static str> {
    let raw = CodePage::default();
    let texts = s.page_texts(Some(raw)).expect("a table with texts");
    let found = page_fit::advise(texts.iter().map(Vec::as_slice));
    found.settled().map(|p| p.label())
}

/// The page a table of `s` opens in: the one its texts settle, else Windows-1252, where it was read. Western texts of
/// two languages settle nothing, and Windows-1252 is theirs all the same.
fn opens_in(s: &Session) -> &'static str {
    told(s).unwrap_or(CodePage::default().label())
}

/// Every text a table shows: its strings, and its byte texts as its page shows them.
fn shown(s: &Session) -> std::collections::BTreeSet<String> {
    let mut out = std::collections::BTreeSet::new();
    let page = s.code_page;
    let texts = s.page_texts(Some(page)).unwrap();
    out.extend(texts.iter().map(|t| page.decode_lossy(t)));
    out
}

#[test]
fn every_old_table_of_one_language_tells_its_page_and_reads_and_saves_in_it() {
    let raw = CodePage::default();
    for (label, texts) in LANGUAGES {
        let written = stored(label, texts);
        for (name, bytes) in files_of(&written) {
            let (first, _) = open_in(name, &bytes, raw);
            assert_eq!(opens_in(&first), *label, "{name} of {label}");
            let (s, format) = open_in(name, &bytes, page(label));
            let seen = shown(&s);
            let missing: Vec<&&str> = texts.iter().filter(|t| !seen.contains(**t)).collect();
            // A table need not hold every text of the list, but what it holds reads as written.
            assert!(
                seen.iter().all(|t| texts.contains(&t.as_str())),
                "{name} of {label} shows a text nobody wrote"
            );
            assert!(missing.len() < texts.len(), "{name} of {label} shows none");
            assert!(
                saved(&s, &format, &bytes) == bytes,
                "{name} of {label} did not save as it was"
            );
        }
    }
}

#[test]
fn an_episode_8_pair_of_one_language_tells_its_page_and_reads_and_saves_in_it() {
    let raw = CodePage::default();
    let store = layouts();
    for (label, texts) in LANGUAGES {
        let (data, names) = ep8_pair_of(&stored(label, texts));
        let open = |page: CodePage| {
            let (format, _) = Ep8Format::of_name("DBMonsterData.SData", page).unwrap();
            let table = format.open(&data, Some(&names), LAYOUT, &store).unwrap();
            (Session::open(&table, &store, page).unwrap(), format)
        };
        assert_eq!(opens_in(&open(raw).0), *label, "{label}");
        let (s, format) = open(page(label));
        let seen = shown(&s);
        assert!(
            texts.iter().all(|t| seen.contains(*t)),
            "{label}: a name is not shown as written"
        );
        let made = format
            .write(&s.doc, &data, Some(&names), &store, &mut Vec::new())
            .unwrap();
        assert!(made == (data.clone(), Some(names.clone())), "{label}");
    }
}

/// No page is chosen for the user when the texts do not say one: plain names, too few texts, two languages in one
/// table, and bytes that are text in no page.
#[test]
fn a_table_that_does_not_say_its_page_is_given_none() {
    let raw = CodePage::default();
    let plain: Vec<Vec<u8>> = ["Short Sword", "Leather Cap", "Healing Potion", "HP +100"]
        .iter()
        .map(|t| t.as_bytes().to_vec())
        .collect();
    let (_, chinese) = LANGUAGES[0];
    let (_, korean) = LANGUAGES[2];
    let few = stored("GBK", &chinese[..2]);
    let mixed = [stored("GBK", chinese), stored("EUC-KR", korean)].concat();
    let mut broken = stored("GBK", chinese);
    for text in &mut broken {
        text.extend(b"\x81\xFF");
    }
    for (why, texts) in [
        ("plain", plain),
        ("few", few),
        ("mixed", mixed),
        ("broken", broken),
    ] {
        for (name, bytes) in files_of(&texts) {
            let (s, _) = open_in(name, &bytes, raw);
            assert_eq!(told(&s), None, "{name}: {why}");
        }
    }
}
