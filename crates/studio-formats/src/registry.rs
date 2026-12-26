//! What a file of an original client is, by its name and its first bytes, and how far the studio supports it.

use serde::{Deserialize, Serialize};

/// How far a format is supported.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum SupportLevel {
    /// A known name: kept byte for byte, never read.
    Recognized,
    /// Read, not written.
    ReadOnly,
    /// Read and written.
    Editable,
}

/// The broad group a format belongs to.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum FormatCategory {
    Archive,
    Table,
    Text,
    Model,
    Animation,
    Effect,
    World,
    Texture,
    Audio,
    Config,
    Other,
}

/// What a file is.
#[derive(Debug, Clone, Serialize)]
pub struct FormatInfo {
    /// Stable id (`legacy-sdata`, `wave`, ...).
    pub id: &'static str,
    pub label: &'static str,
    pub category: FormatCategory,
    pub support: SupportLevel,
    /// `Some(false)` when bytes were given and they lack the expected magic.
    pub magic_ok: Option<bool>,
    /// Extra facts read from the first bytes.
    pub detail: Option<String>,
}

struct Rule {
    id: &'static str,
    label: &'static str,
    category: FormatCategory,
    support: SupportLevel,
    extensions: &'static [&'static str],
    /// The first bytes that say a file is this, any one of them; none when its bytes do not tell.
    magic: &'static [&'static [u8]],
}

use FormatCategory as C;
use SupportLevel as S;

const fn rule(
    id: &'static str,
    label: &'static str,
    category: FormatCategory,
    support: SupportLevel,
    extensions: &'static [&'static str],
) -> Rule {
    Rule {
        id,
        label,
        category,
        support,
        extensions,
        magic: &[],
    }
}

const DDS: &str = "legacy-texture";
const WAVE: &str = "wave";

#[rustfmt::skip]
const RULES: &[Rule] = &[
    rule("sah", "Archive index (data.sah)", C::Archive, S::ReadOnly, &["sah"]),
    rule("saf", "Archive data (data.saf), read through its data.sah", C::Archive, S::ReadOnly, &["saf"]),
    Rule { magic: &[b"DDS "], ..rule(DDS, "Texture (.dds)", C::Texture, S::Editable, &["dds"]) },
    rule(DDS, "Picture (.tga .bmp .jpg .png)", C::Texture, S::Editable, &["tga", "bmp", "jpg", "png"]),
    Rule { magic: &[b"GIF8"], ..rule("gif", "Picture or animation (.gif), its first frame shown", C::Texture, S::ReadOnly, &["gif"]) },
    Rule { magic: &[b"\xABKTX 20\xBB\r\n\x1A\n"], ..rule("ktx2", "Texture (.ktx2)", C::Texture, S::ReadOnly, &["ktx2"]) },
    Rule { magic: &[b"RIFF"], ..rule(WAVE, "Sound (.wav)", C::Audio, S::Editable, &["wav"]) },
    rule("legacy-sdata", "Table (.SData)", C::Table, S::Editable, &["sdata"]),
    rule("legacy-mon", "Model list (.MON)", C::Model, S::Editable, &["mon"]),
    rule("legacy-itm", "Weapon list (.ITM)", C::Model, S::Editable, &["itm"]),
    rule("legacy-mlt", "Body-part list (.MLT)", C::Model, S::Editable, &["mlt"]),
    rule("legacy-alt", "Action list (.ALT)", C::Model, S::Editable, &["alt"]),
    rule("legacy-svmap", "Server map (.svmap)", C::Other, S::Editable, &["svmap"]),
    rule("legacy-pc", "Cloak profile (.PC)", C::Other, S::Editable, &["pc"]),
    rule("legacy-ctl", "Cloth texture list (.CTL)", C::Other, S::Editable, &["ctl"]),
    rule("legacy-dat", "Emblem list (.DAT under cloak\\emblem); any other .DAT is kept as it is", C::Other, S::Editable, &["dat"]),
    rule("legacy-mlx", "Costume set list (.MLX)", C::Other, S::Editable, &["mlx"]),
    rule("legacy-cur", "Windows cursor (.CUR)", C::Other, S::Editable, &["cur"]),
    rule("legacy-3dc", "Character mesh or cloak cloth (.3DC)", C::Model, S::Editable, &["3dc"]),
    rule("legacy-3do", "Item mesh (.3DO)", C::Model, S::Editable, &["3do"]),
    rule("legacy-smod", "Building mesh (.SMOD)", C::Model, S::ReadOnly, &["smod"]),
    rule("legacy-vani", "Vertex animation (.VANI)", C::Model, S::ReadOnly, &["vani"]),
    rule("legacy-dg", "Dungeon mesh (.DG)", C::World, S::Editable, &["dg"]),
    rule("legacy-ani", "Animation clip (.ANI)", C::Model, S::Editable, &["ani"]),
    rule("legacy-eft", "Effect (.EFT)", C::Effect, S::ReadOnly, &["eft"]),
    rule("legacy-3de", "Effect mesh (.3DE)", C::Effect, S::ReadOnly, &["3de"]),
    rule("legacy-seff", "Emitter file (.SEFF)", C::Effect, S::ReadOnly, &["seff"]),
    Rule { magic: &[b"FLD\0", b"DUN\0"], ..rule("legacy-wld", "Map (.WLD)", C::World, S::Editable, &["wld"]) },
    rule("legacy-zon", "Tactics zones (.ZON)", C::World, S::Editable, &["zon"]),
    rule("legacy-wtr", "Water (.WTR)", C::World, S::Editable, &["wtr"]),
    rule("legacy-mani", "Moving-object motion (.MANI)", C::World, S::ReadOnly, &["mani"]),
    rule("legacy-env", "Environment (.ENV)", C::World, S::Editable, &["env"]),
    rule("legacy-ini", "Settings file (.ini)", C::Other, S::Editable, &["ini"]),
    rule("legacy-cfg", "Settings file (.cfg)", C::Other, S::Editable, &["cfg"]),
    rule("legacy-txt", "Text file (.txt)", C::Other, S::Editable, &["txt"]),
    rule("legacy-xml", "XML file (.xml)", C::Other, S::Editable, &["xml"]),
    rule("legacy-fx", "Shader text (.fx)", C::Other, S::Editable, &["fx"]),
    rule("legacy-leftover", "Tool leftover, kept as it is", C::Other, S::Recognized, &["tol", "bat", "bin", "db", "dg_pv"]),
    rule("excluded", "Not game data, kept as it is", C::Other, S::Recognized, &["grp", "psd", "eps", "zip", "exe"]),
];

/// Classifies a file by its first bytes when they are given and are a signature the studio knows (a map's `FLD` or
/// `DUN`, a DDS, a wave), whatever the file is named; otherwise by its name (any path; only the file name is used).
pub fn classify(path: &str, head: Option<&[u8]>) -> FormatInfo {
    let file_name = path.rsplit(['\\', '/']).next().unwrap_or(path);
    let extension = file_name.rsplit_once('.').map_or("", |(_, e)| e);
    let named =
        (RULES.iter()).find(|r| (r.extensions.iter()).any(|e| e.eq_ignore_ascii_case(extension)));
    let starts = |r: &&Rule| head.is_some_and(|h| r.magic.iter().any(|m| h.starts_with(m)));
    let Some(rule) = RULES.iter().find(starts).or(named) else {
        return FormatInfo {
            id: "unknown",
            label: "Unknown (kept as-is)",
            category: C::Other,
            support: S::Recognized,
            magic_ok: None,
            detail: None,
        };
    };
    let config = file_name.eq_ignore_ascii_case("config.ini");
    FormatInfo {
        id: if config { "legacy-config" } else { rule.id },
        label: if config {
            "Client settings (CONFIG.INI)"
        } else {
            rule.label
        },
        category: if config { C::Config } else { rule.category },
        support: rule.support,
        magic_ok: head
            .filter(|_| !rule.magic.is_empty())
            .map(|h| rule.magic.iter().any(|m| h.starts_with(m))),
        detail: (named.map(|r| r.id) != Some(rule.id))
            .then(|| "known by its first bytes".to_owned()),
    }
}

/// Each rule's extensions and its level, in the rules' order: what [`table`] has a row for.
pub fn kinds() -> impl Iterator<Item = (&'static [&'static str], SupportLevel)> {
    RULES.iter().map(|r| (r.extensions, r.support))
}

/// Where the table [`table`] makes stands in `docs/FORMAT_MATRIX.md`: between these two lines.
pub const TABLE_START: &str =
    "<!-- registry:start (made by studio_formats::registry::table; do not edit by hand) -->";
pub const TABLE_END: &str = "<!-- registry:end -->";

/// Every kind of file the studio knows by its name, as a Markdown table: what the studio itself answers when it is
/// asked what a file is ([`classify`]). The document holds this table as the code gives it, and a test keeps it so.
pub fn table() -> String {
    let level = |s: SupportLevel| match s {
        S::Recognized => "kept as it is, never read",
        S::ReadOnly => "read, not written",
        S::Editable => "read and written",
    };
    let mut out =
        String::from("| Files | What the studio calls it | In the studio |\n|---|---|---|\n");
    for r in RULES {
        let files: Vec<String> = r.extensions.iter().map(|e| format!("`.{e}`")).collect();
        let label = r.label.replace('|', "/");
        out.push_str(&format!(
            "| {} | {} | {} |\n",
            files.join(" "),
            label,
            level(r.support)
        ));
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The table in `docs/FORMAT_MATRIX.md` is the one the code gives: a level changed here and not there, or a
    /// format added here and not there, fails. To bring the document up to date, put what this test prints between
    /// the two marker lines.
    #[test]
    #[allow(clippy::expect_used)]
    fn the_table_in_the_format_document_is_the_one_the_code_gives() {
        let path = concat!(env!("CARGO_MANIFEST_DIR"), "/../../docs/FORMAT_MATRIX.md");
        let doc = std::fs::read_to_string(path).expect("docs/FORMAT_MATRIX.md");
        let doc = doc.replace("\r\n", "\n");
        let from = doc
            .find(TABLE_START)
            .expect("the start marker is in the document")
            + TABLE_START.len();
        let to = doc
            .find(TABLE_END)
            .expect("the end marker is in the document");
        let made = table();
        assert_eq!(
            doc[from..to].trim(),
            made.trim(),
            "the document's table is not the code's:\n{made}"
        );
        // Every row says one of the three levels, and every rule is a row.
        assert_eq!(made.lines().count(), RULES.len() + 2);
    }

    #[test]
    fn every_extension_of_a_client_is_known() {
        for extension in [
            "3dc", "3de", "3do", "alt", "ani", "bat", "bin", "bmp", "cfg", "ctl", "cur", "dat",
            "db", "dds", "dg", "dg_pv", "eft", "env", "eps", "exe", "fx", "grp", "ini", "itm",
            "jpg", "mani", "mlt", "mlx", "mon", "pc", "png", "psd", "saf", "sah", "sdata", "seff",
            "smod", "svmap", "tga", "tol", "txt", "vani", "wav", "wld", "wtr", "xml", "zip", "zon",
        ] {
            let info = classify(&format!("Data\\x.{}", extension.to_uppercase()), None);
            assert_ne!(info.id, "unknown", ".{extension}");
        }
        assert_eq!(classify("whatever.qqq", None).id, "unknown");
    }

    #[test]
    fn config_ini_is_told_from_other_settings() {
        assert_eq!(classify("CONFIG.INI", None).id, "legacy-config");
        assert_eq!(classify("client\\config.ini", None).id, "legacy-config");
        assert_eq!(classify("other.ini", None).id, "legacy-ini");
    }

    #[test]
    fn the_first_bytes_are_checked_and_name_a_file_without_a_known_extension() {
        assert_eq!(classify("a.dds", Some(b"DDS |")).magic_ok, Some(true));
        assert_eq!(classify("a.dds", Some(b"\x89PNG")).magic_ok, Some(false));
        assert_eq!(classify("a.tga", Some(b"\0\0\x02")).magic_ok, None);
        assert_eq!(classify("", Some(b"DDS |")).id, "legacy-texture");
        assert_eq!(classify("x.qqq", Some(b"RIFF....WAVE")).id, "wave");
        // A signature is read before the name: a map kept under another name is a map, and so is one named as
        // something else.
        for (name, head) in [
            ("18.wld.bak", &b"FLD\0\0\x04"[..]),
            ("Login2.dat", b"DUN\0DUN_"),
            ("a.tga", b"DUN\0"),
        ] {
            let info = classify(name, Some(head));
            assert_eq!(
                (info.id, info.magic_ok),
                ("legacy-wld", Some(true)),
                "{name}"
            );
            assert_eq!(
                info.detail.as_deref(),
                Some("known by its first bytes"),
                "{name}"
            );
        }
        let named = classify("0.wld", Some(b"FLD\0"));
        assert_eq!(
            (named.id, named.magic_ok, named.detail),
            ("legacy-wld", Some(true), None)
        );
        // A .wld without a map's signature keeps its name's reader, which refuses it; the bytes are said not to fit.
        assert_eq!(classify("0.wld", Some(b"\0\0\0\0")).magic_ok, Some(false));
        assert_eq!(classify("0.wld", None).id, "legacy-wld");
    }
}
