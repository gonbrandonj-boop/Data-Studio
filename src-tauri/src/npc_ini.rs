//! The NPCs that the server's settings files in its `Data` folder name by number. They are read only: what names an NPC
//! that gets another number is listed with its line, to be changed by hand.

use std::path::Path;

use studio_formats::ini::{self, Line};

/// A value that names an NPC: its line, counted from 1, what it is, and the NPC's key.
pub type Named = (usize, String, u64);

type Reader = fn(&[u8]) -> Vec<Named>;

/// The files that name NPCs.
pub const FILES: &[(&str, Reader)] = &[("GuildHouse.ini", guild_house)];

/// What the file `name` of `dir` names; `None`: there is no such file.
pub fn named(dir: &Path, (name, read): &(&str, Reader)) -> Option<std::io::Result<Vec<Named>>> {
    match std::fs::read(studio_formats::disk::below(dir, name)) {
        Ok(bytes) => Some(Ok(read(&bytes))),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => None,
        Err(e) => Some(Err(e)),
    }
}

/// Each key and value of `bytes`, with its line and its section.
fn pairs(bytes: &[u8]) -> Vec<(usize, String, String, String)> {
    let text = |b: &[u8]| String::from_utf8_lossy(b).into_owned();
    let mut section = String::new();
    let mut out = Vec::new();
    for (n, line) in (1..).zip(ini::lines(bytes)) {
        let line: Line = line;
        if let Some(name) = ini::header(bytes, line) {
            section = text(name);
        } else if let Some((key, value)) = ini::pair(bytes, line) {
            out.push((n, section.clone(), text(&bytes[key]), text(&bytes[value])));
        }
    }
    out
}

/// `[NpcLevel_Light]` and `[NpcLevel_Dark]`: the gate keepers (type 2) and merchants (type 1) that each level of a guild
/// house opens. Windows reads the first number of a value.
fn guild_house(bytes: &[u8]) -> Vec<Named> {
    const KEYS: [(&str, u64); 4] = [
        ("gatekeeper", 2),
        ("shopweapon", 1),
        ("shopdefen", 1),
        ("shopgeneral", 1),
    ];
    let one = |(line, section, key, value): (usize, String, String, String)| {
        let level = section.to_ascii_lowercase();
        if level != "npclevel_light" && level != "npclevel_dark" {
            return None;
        }
        let name = key.to_ascii_lowercase();
        let name = name.trim_end_matches(['1', '2', '3']);
        let kind = KEYS.iter().find(|k| k.0 == name)?.1;
        let digits = value.split(|c: char| !c.is_ascii_digit()).next()?;
        let id = digits.parse::<u16>().ok().filter(|id| *id != 0)?;
        let what = format!("Line {line}, [{section}] {key}");
        Some((line, what, kind << 16 | u64::from(id)))
    };
    pairs(bytes).into_iter().filter_map(one).collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_guild_house_names_its_gate_keepers_and_merchants_by_line() {
        let text = b"; ShopWeapon1 = 9\r\n[ShopWeapon]\r\nShopWeapon1=3\r\n[NpcLevel_Dark]\r\nGateKeeper1 = 37\r\n\
            ShopGeneral3=196 ; x\r\nShopDefen2=\r\n";
        let found = guild_house(text);
        let keys: Vec<_> = found.iter().map(|(line, _, key)| (*line, *key)).collect();
        assert_eq!(keys, [(5, 2 << 16 | 37), (6, 1 << 16 | 196)]);
        assert_eq!(found[0].1, "Line 5, [NpcLevel_Dark] GateKeeper1");
    }
}
