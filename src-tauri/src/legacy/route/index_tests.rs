//! [`super::pair_of`] looks only at the entries of the file's folder ([`ClientArchive::in_folder`]): it finds what the
//! scan of every entry of the client found, which [`pair_by_scan`] keeps as it was.
#![allow(clippy::unwrap_used)]

use std::collections::HashMap;
use std::path::Path;

use studio_formats::archive::ClientArchive;
use studio_formats::file_name::name_problem;
use studio_formats::sah::name_hash;
use studio_formats::sdata::ep8_file::Ep8Format;
use studio_formats::tables::text::CodePage;

use super::tests::client_of;
use super::{Pair, split};

/// What the old scan of every entry gave for entry `entry`: its pair's data file and texts, or why it was refused.
fn pair_by_scan(
    pack: &ClientArchive,
    entry: usize,
    page: CodePage,
) -> Result<Option<(usize, Vec<usize>)>, String> {
    let path = pack.display_name(entry);
    let (folder, name) = path.rsplit_once('\\').unwrap_or(("", &path));
    let Some((format, is_text)) = Ep8Format::of_name(name, page) else {
        return Ok(None);
    };
    // The game: of each hash in the folder, the later entry with a name it can use.
    let (bytes_folder, _) = split(pack.entry_name_bytes(entry).unwrap());
    if super::listed_twice(pack.client().index(), bytes_folder).is_some() {
        return Err("listed twice".to_owned());
    }
    let mut read = HashMap::new();
    for i in 0..pack.entries().len() {
        let other = pack.entry_name_bytes(i).unwrap();
        let (dir, file) = split(other);
        if dir.eq_ignore_ascii_case(bytes_folder) && name_problem(other).is_none() {
            read.insert(name_hash(file), i);
        }
    }
    let reads = |i: usize| -> Result<bool, String> {
        let path = pack.entry_name_bytes(i).unwrap();
        let Some(&at) = read.get(&name_hash(split(path).1)) else {
            return Ok(false);
        };
        if at == i {
            return Ok(true);
        }
        match pack
            .entry_name_bytes(at)
            .unwrap()
            .eq_ignore_ascii_case(path)
        {
            true => Ok(false),
            false => Err(format!("{i} and {at} share a hash")),
        }
    };
    let beside = |text: bool, first: &[String]| -> Result<Vec<usize>, String> {
        let mut found = Vec::new();
        for i in 0..pack.entries().len() {
            let other = pack.display_name(i);
            let (dir, other) = other.rsplit_once('\\').unwrap_or(("", &other));
            let Some(stem) = other
                .to_ascii_lowercase()
                .strip_suffix(".sdata")
                .map(str::to_owned)
            else {
                continue;
            };
            let rank = first.iter().position(|f| f.eq_ignore_ascii_case(&stem));
            let fits = Ep8Format::of_name(&stem, page).is_some_and(|(of, is)| {
                dir.eq_ignore_ascii_case(folder) && of.data == format.data && is == text
            });
            if fits && reads(i)? {
                found.push(((rank.unwrap_or(first.len()), stem), i));
            }
        }
        found.sort_by(|a, b| a.0.cmp(&b.0));
        Ok(found.into_iter().map(|(_, i)| i).collect())
    };
    let first = |t: &str| [format!("{t}_USA"), t.to_owned()];
    let exact = format!("{}.SData", format.data);
    if is_text {
        let data = *beside(false, &[format.data.to_owned()])?
            .first()
            .ok_or("only texts")?;
        let others = match format.texts {
            Some(t) => beside(true, &first(t))?,
            None => Vec::new(),
        };
        let texts = std::iter::once(entry).chain(others.into_iter().filter(|&i| i != entry));
        return Ok(Some((data, texts.collect())));
    }
    let real = match folder {
        "" => exact.clone(),
        folder => format!("{folder}\\{exact}"),
    };
    let mut holds = false;
    for i in (0..pack.entries().len()).filter(|&i| pack.display_name(i).eq_ignore_ascii_case(&real))
    {
        holds |= reads(i)?;
    }
    let copy = !name.eq_ignore_ascii_case(&exact) && holds;
    let texts = match format.texts.filter(|_| !copy) {
        Some(t) => beside(true, &first(t))?,
        None => Vec::new(),
    };
    Ok(Some((entry, texts)))
}

/// Every entry of `pack`: what [`super::pair_of`] gives is what the scan gave. How many were paired.
pub(super) fn same_as_scan(pack: &ClientArchive) -> usize {
    let page = CodePage::default();
    let mut paired = 0;
    for entry in 0..pack.entries().len() {
        let now = super::pair_of(pack, entry, page);
        let now = now.map(|p| p.map(|Pair { data, texts, .. }| (data, texts)));
        let was = pair_by_scan(pack, entry, page);
        let name = pack.display_name(entry);
        match (now, was) {
            (Ok(now), Ok(was)) => {
                assert_eq!(now, was, "{name}");
                paired += usize::from(now.is_some());
            }
            (Err(_), Err(_)) => {}
            (now, was) => panic!("{name}: {now:?} against {was:?}"),
        }
    }
    paired
}

fn opened(dir: &Path, folders: &super::tests::Folders<'_>) -> ClientArchive {
    ClientArchive::from_sah_with_keys(
        &client_of(dir, folders),
        crate::legacy::build_pin::is_at,
        &[],
    )
    .unwrap()
}

/// Three folders with the same tables, names in any case, a copy beside the real file, texts in several languages and a text
/// file whose data file is in the other folder only: each pairs within its own folder, as the scan did.
#[test]
fn pairs_within_the_folder_as_the_scan_of_every_entry() {
    let dir = tempfile::tempdir().unwrap();
    let file = |n: &'static str| (n, n.as_bytes().to_vec());
    let pack = opened(
        dir.path(),
        &[
            (
                "Data",
                vec![
                    file("DBItemData.SData"),
                    file("DBItemData (2).SData"),
                    file("DBItemText.SData"),
                    file("dbitemtext_usa.sdata"),
                    file("DBItemText_DEU.SData"),
                    file("DBMonsterText_USA.SData"),
                    file("DBSkillData.SData"),
                ],
            ),
            (
                "Third",
                vec![file("DBSkillData.SData"), file("DBSkillText_USA.SData")],
            ),
            (
                "Other",
                vec![
                    file("DBItemData.SData"),
                    file("DBItemText_USA.SData"),
                    file("DBMonsterData.SData"),
                ],
            ),
        ],
    );
    assert!(same_as_scan(&pack) >= 8);
    // The index lists each folder's entries in order, in any case.
    let data = pack.in_folder(b"DATA").to_vec();
    assert_eq!(data, (0..7).collect::<Vec<_>>());
    assert_eq!(pack.in_folder(b"other").len(), 3);
    assert!(pack.in_folder(b"Data\\none").is_empty());
}
