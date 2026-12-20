//! Skill formats on the sample clients (`STUDIO_LEGACY_SAMPLES`; ignored unless asked for with
//! `--ignored`; unset, they fail), read only from their data.sah/data.saf into memory: Episode 4's and
//! 5's skills as Episode 6's `Skill4.SData` and `Skill5.SData`, the old files round trip byte for byte, Episode 6 into
//! Episode 5 lists what it cannot hold, Episode 8's BinarySData against its legacy files and back.

#![allow(clippy::unwrap_used, clippy::expect_used)]

use crate::sdata::episode::{Change, change};
use crate::sdata::episode_db::LANGUAGES;
use crate::sdata::skill::{SkillFile, SkillRecord};
use crate::sdata::skill_old::{self, MAP};
use crate::sdata::tests::real_files;
use crate::sdata::{Kind, envelope};

const SKILL: &str = "\\character\\skill.sdata";
const NPC_SKILL: &str = "\\monster\\npcskill.sdata";
const SKILL4: &str = "\\character\\skill4.sdata";
const SKILL5: &str = "\\character\\skill5.sdata";

/// The plain body of the file `suffix` of `client`.
fn file_of(client: &str, suffix: &str) -> Option<Vec<u8>> {
    let files = real_files(suffix.to_ascii_lowercase().as_bytes())?;
    let bytes = files.into_iter().find(|(c, _)| *c == client)?.1;
    Some(envelope::open(&bytes).map(|b| b.to_vec()).unwrap_or(bytes))
}

fn kind_of(suffix: &str) -> Kind {
    if suffix == NPC_SKILL {
        Kind::NpcSkill
    } else {
        Kind::Skill
    }
}

fn to(kind: Kind, body: &[u8], target: &str) -> Change {
    let source = [(kind.file_name().to_owned(), body.to_vec())];
    change(kind, &source, target, Some(false), &[]).unwrap()
}

/// On the old NPC skill levels with a value in bytes 4-5 whose other mapped bytes equal Episode 6's or 8's level,
/// (those levels, those with bytes 4-5 equal too); the old bytes 6-7 are 0 in every level of the four old files.
#[test]
#[ignore = "needs STUDIO_LEGACY_SAMPLES, the folder of the sample clients"]
fn step_0_old_bytes_4_5_are_episode_6s_and_old_bytes_6_7_are_0() {
    let mut measured = Vec::new();
    for (client, against) in [
        ("EP4", "EP6"),
        ("EP5", "EP6"),
        ("EP4", "EP8"),
        ("EP5", "EP8"),
    ] {
        let (Some(old), Some(wide)) = (file_of(client, NPC_SKILL), file_of(against, NPC_SKILL))
        else {
            return;
        };
        let (old, wide) = (
            skill_old::read(&old).unwrap(),
            SkillFile::parse(&wide).unwrap(),
        );
        let (mut aligned, mut equal) = (0, 0);
        for (o, w) in old.skills.iter().zip(&wide.skills) {
            for (o, w) in o.iter().zip(w) {
                let mapped = |&(at, to, n): &(usize, usize, usize)| {
                    let (at, to, n) = if at == 0 { (0, 0, 4) } else { (at, to, n) };
                    o.tail[at..at + n] == w.tail[to..to + n]
                };
                if MAP.iter().all(mapped) && o.tail[4..6] != [0, 0] {
                    aligned += 1;
                    equal += usize::from(o.tail[4..6] == w.tail[4..6]);
                }
            }
        }
        eprintln!(
            "{client} NpcSkill against {against}'s: {aligned} levels with bytes 4-5 set, {equal} equal there"
        );
        measured.push((aligned, equal));
    }
    assert_eq!(measured, [(114, 113), (200, 199), (49, 49), (172, 172)]);
    for client in ["EP4", "EP5"] {
        for suffix in [SKILL, NPC_SKILL] {
            let old = skill_old::read(&file_of(client, suffix).unwrap()).unwrap();
            let set = |l: &&skill_old::OldRecord| l.tail[skill_old::RAW] != [0, 0];
            assert_eq!(
                old.skills.iter().flatten().filter(set).count(),
                0,
                "{client} {suffix}"
            );
        }
    }
}

fn is_empty_record(level: &SkillRecord) -> bool {
    level.name == [0] && level.description == [0] && level.tail.iter().all(|&b| b == 0)
}

/// `Skill4.SData` and `Skill5.SData` hold, after Episode 4's 3 and Episode 5's 9 levels, the game's empty record
/// (two texts of one NUL, 138 zeros), and 0 in bytes 6-8 and 97..118 (Episode 6's places the old record has none of).
#[test]
#[ignore = "needs STUDIO_LEGACY_SAMPLES, the folder of the sample clients"]
fn step_0_skill4_and_skill5_after_the_old_levels_are_empty_records() {
    for (suffix, levels, skills) in [(SKILL4, 3, 326), (SKILL5, 9, 374)] {
        let Some(body) = file_of("EP6", suffix) else {
            return;
        };
        let file = SkillFile::parse(&body).unwrap();
        assert_eq!(file.skills.len(), skills);
        let mut after = file.skills.iter().flat_map(|s| s[levels..].iter());
        assert!(after.all(is_empty_record), "{suffix}");
        let new = |l: &&SkillRecord| l.tail[6..9] != [0; 3] || l.tail[97..118] != [0; 21];
        assert_eq!(
            file.skills.iter().flatten().filter(new).count(),
            0,
            "{suffix}"
        );
    }
}

/// The levels of `a` and `b` that are equal, and the others: `skill:level`, the record bytes that differ, and whether the
/// texts differ only by the CR LFs ending `a`'s description.
fn compare(a: &[u8], b: &[u8]) -> (usize, Vec<(String, Vec<usize>, bool)>) {
    let (a, b) = (SkillFile::parse(a).unwrap(), SkillFile::parse(b).unwrap());
    assert_eq!(a.skills.len(), b.skills.len());
    let (mut equal, mut other) = (0, Vec::new());
    for (g, (x, y)) in a.skills.iter().zip(&b.skills).enumerate() {
        for (l, (p, q)) in x.iter().zip(y).enumerate() {
            if p == q {
                equal += 1;
                continue;
            }
            let at: Vec<usize> = (0..p.tail.len())
                .filter(|&i| p.tail[i] != q.tail[i])
                .collect();
            let mut trimmed = p.description.strip_suffix(b"\0").unwrap_or(&p.description);
            while let Some(d) = trimmed.strip_suffix(b"\r\n") {
                trimmed = d;
            }
            let crlf = [trimmed, b"\0"].concat();
            let texts =
                p.name == q.name && (p.description == q.description || crlf == q.description);
            other.push((format!("{}:{}", g + 1, l + 1), at, texts));
        }
    }
    (equal, other)
}

#[test]
#[ignore = "needs STUDIO_LEGACY_SAMPLES, the folder of the sample clients"]
fn episode_4s_and_5s_skills_as_15_levels_are_episode_6s_skill4_and_skill5() {
    // Episode 6 changed `type_show` (byte 20) in 9 of Episode 4's levels, and dropped the CR LFs ending 278 of Episode
    // 5's descriptions (268 one, 10 two); nothing else differs.
    for (client, ep6, levels, shown, crlf) in [
        ("EP4", SKILL4, 326 * 15, 9, 0),
        ("EP5", SKILL5, 374 * 15, 0, 278),
    ] {
        let (Some(old), Some(theirs)) = (file_of(client, SKILL), file_of("EP6", ep6)) else {
            return;
        };
        let made = to(Kind::Skill, &old, "ep6");
        assert!(made.lost.is_empty(), "{:?}", made.lost);
        let (equal, other) = compare(&made.outputs[0].bytes, &theirs);
        let type_show: Vec<&String> = other
            .iter()
            .filter(|o| o.1 == [20] && o.2)
            .map(|o| &o.0)
            .collect();
        let ended = other.iter().filter(|o| o.1.is_empty() && o.2).count();
        eprintln!(
            "{client} Skill as 15 levels against EP6's {ep6}: {equal} of {levels} levels equal; type_show other in \
             {type_show:?}; {ended} descriptions other by the CR LFs ending them"
        );
        assert_eq!(
            (equal, type_show.len(), ended),
            (levels - shown - crlf, shown, crlf)
        );
        assert_eq!(other.len(), shown + crlf);
    }
}

#[test]
#[ignore = "needs STUDIO_LEGACY_SAMPLES, the folder of the sample clients"]
fn episode_6s_skill4_as_3_levels_is_episode_4s_skill_but_9_bytes() {
    let (Some(skill4), Some(ep4)) = (file_of("EP6", SKILL4), file_of("EP4", SKILL)) else {
        return;
    };
    let made = to(Kind::Skill, &skill4, "ep4");
    assert!(made.lost.is_empty(), "{:?}", made.lost);
    let out = &made.outputs[0].bytes;
    assert_eq!(out.len(), ep4.len());
    assert_eq!(out.iter().zip(&ep4).filter(|(a, b)| a != b).count(), 9);
}

/// Episode 4's and 5's Skill.SData and NpcSkill.SData through Episode 6's form, Episode 8's legacy one and the other
/// old one come back byte for byte (Episode 5's through Episode 4's would leave out levels 4-9).
#[test]
#[ignore = "needs STUDIO_LEGACY_SAMPLES, the folder of the sample clients"]
fn the_old_skill_files_round_trip_byte_for_byte() {
    for (client, own, other) in [("EP4", "ep4", "ep5"), ("EP5", "ep5", "ep6")] {
        for suffix in [SKILL, NPC_SKILL] {
            let Some(body) = file_of(client, suffix) else {
                return;
            };
            let kind = kind_of(suffix);
            for via in ["ep6", "ep8", other] {
                let there = to(kind, &body, via);
                assert!(
                    there.lost.is_empty(),
                    "{client} {suffix} {via}: {:?}",
                    there.lost
                );
                let back = to(kind, &there.outputs[0].bytes, own);
                assert!(
                    back.lost.is_empty(),
                    "{client} {suffix} {via}: {:?}",
                    back.lost
                );
                assert!(back.outputs[0].bytes == body, "{client} {suffix} via {via}");
            }
            eprintln!("{client} {suffix}: through ep6, ep8, {other} and back, byte for byte");
        }
    }
}

#[test]
#[ignore = "needs STUDIO_LEGACY_SAMPLES, the folder of the sample clients"]
fn episode_6s_skills_into_episode_5_list_what_it_cannot_hold() {
    for suffix in [SKILL, NPC_SKILL] {
        let Some(body) = file_of("EP6", suffix) else {
            return;
        };
        let made = to(kind_of(suffix), &body, "ep5");
        for lost in &made.lost {
            eprintln!("EP6 {suffix} -> ep5, not kept: {}", lost.line());
        }
        assert_eq!(skill_old::read(&made.outputs[0].bytes).unwrap().levels, 9);
        let lines: Vec<&str> = made.lost.iter().map(|l| l.what.as_str()).collect();
        if suffix == SKILL {
            for what in ["unknown06", "ability_types", "ability_values"] {
                assert!(lines.contains(&what), "{what}: {lines:?}");
            }
            assert!(
                lines.iter().any(|l| l.starts_with("levels 10-15")),
                "{lines:?}"
            );
        }
    }
}

/// Episode 8's DBSkillData or DBNpcSkillData with its six text files, named as the change wants them.
fn binary_sdata(npc: bool) -> Option<Vec<(String, Vec<u8>)>> {
    let (data, text) = if npc {
        ("DBNpcSkillData", "DBNpcSkillText")
    } else {
        ("DBSkillData", "DBSkillText")
    };
    let ep8 = |name: &str| {
        let suffix = format!("\\binarysdata\\{name}").to_ascii_lowercase();
        let files = real_files(suffix.as_bytes())?;
        Some(files.into_iter().find(|(c, _)| *c == "EP8")?.1)
    };
    let mut files = vec![(format!("{data}.SData"), ep8(&format!("{data}.SData"))?)];
    for lang in LANGUAGES {
        let name = format!("{text}_{lang}.SData");
        files.push((name.clone(), ep8(&name)?));
    }
    Some(files)
}

#[test]
#[ignore = "needs STUDIO_LEGACY_SAMPLES, the folder of the sample clients"]
fn episode_8s_db_skills_against_its_legacy_files_and_back_byte_for_byte() {
    for (npc, suffix) in [(false, SKILL), (true, NPC_SKILL)] {
        let (Some(files), Some(legacy)) = (binary_sdata(npc), file_of("EP8", suffix)) else {
            return;
        };
        let kind = kind_of(suffix);
        let usa = [files[0].clone(), files[6].clone()];
        let made = change(kind, &usa, "ep8", Some(false), &[]).unwrap();
        for lost in &made.lost {
            eprintln!("{} -> 15 levels, not kept: {}", files[0].0, lost.line());
        }
        let db = SkillFile::parse(&made.outputs[0].bytes).unwrap();
        let theirs = SkillFile::parse(&legacy).unwrap();
        let (mut shared, mut equal, mut tails) = (0, 0, 0);
        for (x, y) in db.skills.iter().zip(&theirs.skills) {
            for (p, q) in x.iter().zip(y) {
                shared += 1;
                equal += usize::from(p == q);
                tails += usize::from(p.tail == q.tail);
            }
        }
        eprintln!(
            "{}: {} skills; {suffix}: {} skills; of {shared} levels in both, {equal} equal, {tails} with the same 138 bytes",
            files[0].0,
            db.skills.len(),
            theirs.skills.len()
        );
        // The samples' numbers: the NPC skills' bytes agree on every level both files have.
        let measured = if npc {
            (10_230, 10_230)
        } else {
            (8_460, 7_124)
        };
        assert_eq!((shared, tails), measured, "{}", files[0].0);
        // And back over the same seven files: byte for byte.
        let source = [(kind.file_name().to_owned(), made.outputs[0].bytes.clone())];
        let back = change(kind, &source, "ep8-db", None, &files).unwrap();
        assert!(back.lost.is_empty(), "{:?}", back.lost);
        let back: Vec<(String, Vec<u8>)> = back
            .outputs
            .into_iter()
            .map(|o| (o.name, o.bytes))
            .collect();
        assert!(
            back == files,
            "{} and its six texts, byte for byte",
            files[0].0
        );
        eprintln!(
            "{} + 6 texts -> 15 levels -> back: byte for byte",
            files[0].0
        );
    }
}

/// The sample's `DBNpcSkillText_ITA` lists 254 keys twice with other texts; opened in Italian, each is
/// listed by key with that file before anything is written. The other languages' files, and DBSkillText's (one key
/// twice in FRC and ITA, with the same texts), give no such line.
#[test]
#[ignore = "needs STUDIO_LEGACY_SAMPLES, the folder of the sample clients"]
fn episode_8s_texts_listed_twice_are_listed_by_key_and_language() {
    for (npc, kind) in [(true, Kind::NpcSkill), (false, Kind::Skill)] {
        let Some(files) = binary_sdata(npc) else {
            return;
        };
        for (i, lang) in LANGUAGES.iter().enumerate() {
            let source = [files[0].clone(), files[i + 1].clone()];
            let made = change(kind, &source, "ep6", Some(false), &[]).unwrap();
            let twice = made
                .lost
                .iter()
                .find(|l| l.what.starts_with("earlier texts"));
            let count = twice.map_or(0, |l| l.count);
            eprintln!(
                "{} with {lang}: {count} keys with earlier texts not kept",
                files[0].0
            );
            let expected = if npc && *lang == "ITA" { 254 } else { 0 };
            assert_eq!(count, expected, "{} {lang}", files[0].0);
            if let Some(line) = twice {
                assert!(
                    line.what.contains(&format!("_{lang}.SData")),
                    "{}",
                    line.what
                );
            }
        }
    }
}
