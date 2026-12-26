//! The kinds of table the studio edits: a four-letter id each, and the root table that kind has in the built-in layout.

/// The root table of each kind.
const ROOT_TABLES: &[(&[u8; 4], &str)] = &[
    (b"ITEM", "ItemTable"),
    (b"MONS", "MonsterTable"),
    (b"SKIL", "SkillTable"),
    (b"NPCQ", "NpcQuestTable"),
    (b"CASH", "CashTable"),
    (b"SETI", "SetItemTable"),
    (b"KILL", "KillStatusTable"),
    (b"DLCL", "DualLayerClothesTable"),
    (b"GILD", "GuildHouseTable"),
    (b"TRMD", "TransformModelTable"),
    (b"TRWP", "TransformWeaponModelTable"),
    (b"SIGL", "SigilTable"),
    (b"SIGE", "SigilEffectTable"),
    (b"WSKN", "WeaponSkinTable"),
    (b"COLS", "ColumnsTable"),
    (b"PRST", "PriestTalkTable"),
    (b"MONX", "MonsterExTable"),
    (b"MLT_", "Mapping"),
    (b"ITM_", "Mapping"),
    (b"ALT_", "ActionTable"),
    (b"MON_", "ModelCatalog"),
    (b"EMBL", "EmblemList"),
    (b"CPRO", "ClothProfile"),
    (b"CTEX", "ClothTextureList"),
];

/// A table kind as printable text (non-printable bytes as `.`).
pub fn fourcc_text(code: &[u8; 4]) -> String {
    code.iter()
        .map(|&b| if b.is_ascii_graphic() { b as char } else { '.' })
        .collect()
}

/// The name of the root table of a kind.
pub fn root_object_name(schema_id: &[u8; 4]) -> Option<&'static str> {
    ROOT_TABLES
        .iter()
        .find(|(id, _)| *id == schema_id)
        .map(|(_, name)| *name)
}
