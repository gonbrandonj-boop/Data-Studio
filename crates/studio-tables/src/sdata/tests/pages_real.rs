//! Real (`STUDIO_LEGACY_SAMPLES`): what the texts of the sample clients' own tables say of their code page
//! (`tables/page_fit.rs`). Counts and page names only, no text; each file is read from its client's `data.saf` into
//! memory and nothing is written. Ignored unless asked for (`--ignored --nocapture`).

#![allow(clippy::unwrap_used, clippy::expect_used)]

use super::*;
use crate::tables::page_fit;

/// The tables with text, by the end of their path in a client.
const TABLES: [&str; 7] = [
    "\\item\\item.sdata",
    "\\monster\\monster.sdata",
    "\\character\\skill.sdata",
    "\\character\\npcskill.sdata",
    "\\npc\\npcquest.sdata",
    "\\item\\cash.sdata",
    "\\item\\setitem.sdata",
];

/// Each table of each sample read as the studio reads it for the advice: in Windows-1252, which keeps every byte.
#[test]
#[ignore = "needs STUDIO_LEGACY_SAMPLES, the folder of the sample clients"]
fn the_sample_clients_tables_settle_on_a_page_or_say_why_not() {
    let raw = CodePage::default();
    let store = layouts();
    let mut read = 0;
    for suffix in TABLES {
        let name = suffix.rsplit('\\').next().unwrap();
        for (client, bytes) in real_files(suffix.as_bytes()).unwrap() {
            let Ok((table, _)) = file::open(name, &bytes, LAYOUT, &store, raw) else {
                eprintln!("{client} {name}: does not open by this name");
                continue;
            };
            let session = Session::open(&table, &store, raw).unwrap();
            let texts = session.page_texts(Some(raw)).unwrap_or_default();
            let found = page_fit::advise(texts.iter().map(Vec::as_slice));
            let fits: Vec<String> = (found.fits.iter())
                .map(|f| {
                    let pages: Vec<&str> = f.pages.iter().map(CodePage::label).collect();
                    format!(
                        "{} share {:.3} letters {} unread {}",
                        pages.join("/"),
                        f.share,
                        f.letters,
                        f.unread
                    )
                })
                .collect();
            eprintln!(
                "{client} {name}: {} texts past ASCII; settled {:?}; ahead {:.3}; {} taken for another page's; {}",
                found.texts,
                found.settled().map(|p| p.label()),
                found.ahead,
                found.foreign,
                fits.join(" | ")
            );
            read += 1;
        }
    }
    assert!(read > 0, "no table of a sample was read");
}

/// Texts of a client that is not among the samples, to see what the advice says of them: `STUDIO_PAGE_TEXTS` names a
/// UTF-8 file of one text a line, kept outside the project, and `STUDIO_PAGE_TEXTS_PAGE` the page a client stores them
/// in. Counts and page names only.
#[test]
#[ignore = "needs STUDIO_PAGE_TEXTS, a file of texts, and STUDIO_PAGE_TEXTS_PAGE, their code page"]
fn texts_from_a_file_settle_on_the_page_they_are_stored_in() {
    let file = std::env::var_os("STUDIO_PAGE_TEXTS").expect("STUDIO_PAGE_TEXTS is not set");
    let label = std::env::var("STUDIO_PAGE_TEXTS_PAGE").expect("STUDIO_PAGE_TEXTS_PAGE is not set");
    let page = CodePage::from_label(&label).unwrap();
    let lines = std::fs::read_to_string(file).unwrap();
    let stored: Vec<Vec<u8>> = (lines.lines())
        .filter(|l| !l.trim().is_empty())
        .map(|l| page.encode_exact(l.trim()).unwrap())
        .collect();
    let found = page_fit::advise(stored.iter().map(Vec::as_slice));
    let fit = found.fits.first().expect("no page fits");
    eprintln!(
        "{} texts; share {:.3}; letters {}; unread {}; ahead {:.3}; settled {:?}",
        found.texts,
        fit.share,
        fit.letters,
        fit.unread,
        found.ahead,
        found.settled().map(|p| p.label())
    );
    assert_eq!(found.settled().map(|p| p.label()), Some(page.label()));
}
