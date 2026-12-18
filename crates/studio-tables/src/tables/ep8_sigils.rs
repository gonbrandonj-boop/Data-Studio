//! Episode 8's sigils (`DBSigilData`), their effects (`DBSigilEffectData`) and weapon skins (`DBWeaponSkinData`): the
//! rules and checks of that client's own loader, which skips a row it refuses. The messages are the client's.
//! Read from the client of 2026 (loader 0x14005A250, effect rows 0x140049A90, weapon skins 0x140059640).

use super::labels::{Formula, Target};
use super::rules::{FieldKind, FieldRule, Identity, RootRules, RowRule, f, r};
use super::{Issue, Step, TableDocument};
use crate::sdata::fields::{int_of, tables_of};

use FieldKind::{UpTo, Variable};

const LIST: &str = "records";
/// The item type of a sigil: a sigil's number is its item's type id.
const SIGIL_TYPE: u8 = 140;

/// A number column with a note: [`Variable`] leaves a scalar as any number the field holds.
const fn note(object: &'static str, field: &'static str, note: &'static str) -> FieldRule {
    f(object, field, Variable, note)
}

pub const SIGILS: RootRules = RootRules {
    schema_id: "SIGL",
    rows: &[RowRule {
        field: LIST,
        // A second row of one sigil is refused ("repeated"): the first counts.
        identity: Identity::FirstMatchId { field: "sigil" },
        referenced_by: "sigil items (type 140) by their type id, and DBSigilEffectData's ownerid",
        inner: None,
        label: None,
        names: None,
    }],
    refs: &[r(
        "Sigil",
        &["sigil"],
        Target::Item,
        Formula::TypeIdOf(SIGIL_TYPE),
    )],
    fields: &[
        f("SigilTable", LIST, Variable, ""),
        f(
            "Sigil",
            "sigil",
            UpTo(255),
            "the sigil: the type id of its item of type 140; 1 to 255, once each",
        ),
        note(
            "Sigil",
            "family",
            "its family, whose set bonus DBSigilEffectData gives (owner 2); 0 for none",
        ),
        note(
            "Sigil",
            "familyname",
            "the text id of the family's name in the tooltip; 0 shows \"family\" and its number",
        ),
        f(
            "Sigil",
            "unique",
            UpTo(1),
            "1 marks the sigil unique in its tooltip",
        ),
        f(
            "Sigil",
            "host",
            UpTo(2),
            "1 goes into an earring, 2 into a weapon skin (item types 201 to 215)",
        ),
    ],
    semantic: Some(sigils),
    recipes: &[],
    notes: &[
        "Sigils that go into earrings and weapon skins. The game skips a row it refuses; saving is refused first.",
    ],
};

pub const SIGIL_EFFECTS: RootRules = RootRules {
    schema_id: "SIGE",
    rows: &[RowRule {
        field: LIST,
        // A second row of one id is refused ("id repeated"); the rows are shown in file order.
        identity: Identity::FirstMatchId { field: "id" },
        referenced_by: "nothing: an effect belongs to its sigil or family",
        inner: None,
        label: None,
        names: None,
    }],
    refs: &[],
    fields: &[
        f("SigilEffectTable", LIST, Variable, ""),
        note(
            "SigilEffect",
            "id",
            "the effect's number: above 0, once each",
        ),
        f(
            "SigilEffect",
            "owner",
            UpTo(2),
            "1: one sigil's effect; 2: a family's set bonus",
        ),
        note(
            "SigilEffect",
            "ownerid",
            "the sigil (owner 1, 1 to 255, with a DBSigilData row) or the family (owner 2)",
        ),
        f(
            "SigilEffect",
            "count",
            UpTo(18),
            "owner 2: how many of the family's sigils must be worn, 1 to 18; owner 1: 0",
        ),
        f(
            "SigilEffect",
            "cond",
            UpTo(6),
            "when: 0 always; 1 by the wearer's HP (condvalue %); 2 for condvalue s after a kill; 3, 4 (no value); 5, 6 \
             by the target's HP (condvalue %)",
        ),
        note(
            "SigilEffect",
            "condvalue",
            "cond 1, 5, 6: a percent, 1 to 99; cond 2: seconds, 1 to 3600",
        ),
        f(
            "SigilEffect",
            "condvalue2",
            UpTo(2),
            "cond 2: which of the three after-kill texts, 0 to 2",
        ),
        f(
            "SigilEffect",
            "kind",
            UpTo(6),
            "1 ability, 2 property, 3 proc, 4 empowered hit, 5 poison, 6 streak: p1 to p5 follow it",
        ),
        note(
            "SigilEffect",
            "p1",
            "ability: the stat (1 max HP; 1-31, 35-39, 43, 45-49, 73-78, 87, 88); property: 1 to 10 (4 lifesteal, 5 \
             reflect); proc: the trigger (1 on hit, 2, 3 on kill); empowered hit: 1; poison: the monster skill (level \
             100); streak: hits, 2 to 50",
        ),
        note(
            "SigilEffect",
            "p2",
            "ability, property: the value, not 0; proc: the skill; empowered hit, streak: a percent above 0; poison: a \
             percent, 1 to 1000",
        ),
        note(
            "SigilEffect",
            "p3",
            "proc: the skill's level, 1 to 15 or 100; poison: 0; streak: seconds, 1 to 3600",
        ),
        note(
            "SigilEffect",
            "p4",
            "proc, empowered hit, poison: the chance in 10000ths, 1 to 10000",
        ),
        note(
            "SigilEffect",
            "p5",
            "proc, empowered hit, poison: the cooldown in milliseconds, 0 or more",
        ),
    ],
    semantic: Some(effects),
    recipes: &[],
    notes: &[
        "What sigils and their families give. The game skips a row it refuses, and an effect of a sigil without a \
         DBSigilData row; saving is refused first, except for that one, which is in the other file.",
    ],
};

pub const WEAPON_SKINS: RootRules = RootRules {
    schema_id: "WSKN",
    rows: &[RowRule {
        field: LIST,
        // A map by skin and weapon type.
        identity: Identity::Together {
            fields: &["skin", "type"],
        },
        referenced_by: "weapon skin items (types 201 to 215, 219, 234) by their skin number",
        inner: None,
        label: None,
        names: None,
    }],
    refs: &[],
    fields: &[
        f("WeaponSkinTable", LIST, Variable, ""),
        f(
            "WeaponSkin",
            "skin",
            UpTo(u32::MAX as usize),
            "the skin number its item holds; above 0",
        ),
        f(
            "WeaponSkin",
            "type",
            UpTo(34),
            "the weapon's item type it is drawn on: 1 to 15, or the shields 19 and 34",
        ),
        f(
            "WeaponSkin",
            "weapon",
            UpTo(0xFFFF),
            "the model the Alliance of Light sees; 0 keeps the weapon's own",
        ),
        f(
            "WeaponSkin",
            "weapon1",
            UpTo(0xFFFF),
            "the model the Union of Fury sees; 0 keeps the weapon's own",
        ),
    ],
    semantic: Some(skins),
    recipes: &[],
    notes: &[
        "Weapon skins, drawn when the game's weapon skin option is on. The game drops a row it refuses, unsaid.",
    ],
};

/// Episode 8's notes on its transform tables.
const TRMD_FIELDS: &[FieldRule] = &[
    f("TransformModelTable", LIST, Variable, ""),
    f(
        "TransformModel",
        "parts",
        FieldKind::Fixed(6),
        "top, hand, bottom, shoe, empty, helmet: the models of the transformed body; 0 draws no part, and \
                     transformation 0 is the character's own",
    ),
];
const TRWP_FIELDS: &[FieldRule] = &[f(
    "TransformWeaponModelTable",
    LIST,
    Variable,
    "type: the weapon's item type (an off-hand of type 5 or 15 takes the main hand's row); weapon: the \
                 Alliance of Light's model; weapon1: the Union of Fury's",
)];

/// Episode 8's own forms of the transform tables, as its `DB*` files are read (0x140058100, 0x140058C90): a later
/// row of one id replaces an earlier one.
pub fn transform_form(base: &'static RootRules) -> Option<RootRules> {
    let (key, fields): (&'static str, &'static [FieldRule]) = match base.schema_id {
        "TRMD" => ("id", TRMD_FIELDS),
        "TRWP" => ("type", TRWP_FIELDS),
        _ => return None,
    };
    let row = RowRule {
        identity: Identity::LastMatchId { field: key },
        ..*base.rows.first()?
    };
    // Made once and kept, like the rules beside them ([`super::ep8_checks::rules`]).
    Some(RootRules {
        rows: vec![row].leak(),
        fields,
        ..*base
    })
}

/// One row's problems: the column and the client's words.
type Faults = Vec<(&'static str, String)>;

/// `doc`'s rows as their columns' numbers, each by `columns` in order, then `check` on each: an error per problem.
fn each_row<const N: usize>(
    doc: &TableDocument,
    columns: [&str; N],
    mut check: impl FnMut(usize, [i64; N]) -> Faults,
) -> Vec<Issue> {
    let schema = &doc.schema;
    let Ok(rows) = tables_of(schema, &doc.root, LIST) else {
        return Vec::new();
    };
    let mut out = Vec::new();
    for (i, row) in rows.iter().enumerate() {
        let values = columns.map(|c| int_of(schema, row, c).unwrap_or_default() as i64);
        for (column, why) in check(i, values) {
            out.push(Issue {
                severity: "error",
                message: format!("row {}: {why}", i + 1),
                path: vec![
                    Step::Field(LIST.to_owned()),
                    Step::Index(i),
                    Step::Field(column.to_owned()),
                ],
            });
        }
    }
    out
}

/// The client's checks of `DBSigilData` (0x14004A950).
fn sigils(doc: &TableDocument, _: Option<&str>) -> Vec<Issue> {
    let mut seen = std::collections::HashSet::new();
    each_row(
        doc,
        ["sigil", "family", "unique", "host"],
        |_, [sigil, family, unique, host]| {
            let mut out = Faults::new();
            if !(1..=255).contains(&sigil) {
                out.push(("sigil", "bad values: the sigil is 1 to 255".to_owned()));
            } else if !seen.insert(sigil) {
                out.push(("sigil", format!("sigil {sigil} repeated")));
            }
            if family < 0 {
                out.push(("family", "bad values: the family is 0 or more".to_owned()));
            }
            if !(0..=1).contains(&unique) {
                out.push(("unique", "bad values: unique is 0 or 1".to_owned()));
            }
            if !(1..=2).contains(&host) {
                out.push((
                    "host",
                    "host must be 1 (earring) or 2 (weapon skin)".to_owned(),
                ));
            }
            out
        },
    )
}

/// Ability types a sigil may give (kind 1).
fn sigil_ability(p1: i64) -> bool {
    matches!(p1, 1..=31 | 35..=39 | 43 | 45..=49 | 73..=78 | 87 | 88)
}

/// The client's checks of `DBSigilEffectData` (0x140049A90).
fn effects(doc: &TableDocument, _: Option<&str>) -> Vec<Issue> {
    const COLUMNS: [&str; 12] = [
        "id",
        "owner",
        "ownerid",
        "count",
        "cond",
        "condvalue",
        "condvalue2",
        "kind",
        "p1",
        "p2",
        "p3",
        "p4",
    ];
    let mut seen = std::collections::HashSet::new();
    let mut issues = each_row(doc, COLUMNS, |_, v| {
        let [
            id,
            owner,
            ownerid,
            count,
            cond,
            condvalue,
            condvalue2,
            kind,
            p1,
            p2,
            p3,
            p4,
        ] = v;
        let mut out = Faults::new();
        let mut no = |column, why: &str| out.push((column, why.to_owned()));
        if id <= 0 {
            no("id", "id must be > 0");
        } else if !seen.insert(id) {
            no("id", "id repeated");
        }
        match owner {
            1 if !(1..=255).contains(&ownerid) => no("ownerid", "sigil owner id must be 1-255"),
            1 if count != 0 => no("count", "count is only for families"),
            2 if ownerid < 1 => no("ownerid", "family id must be > 0"),
            2 if !(1..=18).contains(&count) => no("count", "family count must be 1-18"),
            1 | 2 => {}
            _ => no("owner", "owner must be 1 (sigil) or 2 (family)"),
        }
        match cond {
            1 | 5 | 6 if !(1..=99).contains(&condvalue) => {
                no("condvalue", "HP condition needs condvalue 1-99")
            }
            2 if !(1..=3600).contains(&condvalue) => {
                no("condvalue", "after-kill condition needs condvalue 1-3600 s")
            }
            2 if !(0..=2).contains(&condvalue2) => {
                no("condvalue2", "after-kill condvalue2 must be 0-2")
            }
            0..=6 => {}
            _ => no("cond", "unknown cond"),
        }
        let wearer = (0..=2).contains(&cond);
        match kind {
            1 => {
                if !sigil_ability(p1) {
                    no("p1", "ability type not usable by a sigil");
                }
                if p2 == 0 {
                    no("p2", "ability value is 0");
                }
                if !wearer {
                    no("cond", "abilities only take the wearer's conditions (0-2)");
                }
                if cond == 1 && p1 == 1 && p2 < 0 {
                    no(
                        "p2",
                        "a max HP loss under an own-HP condition would switch itself on and off",
                    );
                }
            }
            2 => {
                if !(1..=10).contains(&p1) {
                    no("p1", "unknown property");
                }
                if p2 == 0 {
                    no("p2", "property value is 0");
                }
                if matches!(p1, 4 | 5) && p2 < 0 {
                    no("p2", "lifesteal and reflect must be > 0");
                }
                if matches!(p1, 9 | 10) && !wearer {
                    no(
                        "cond",
                        "speed properties only take the wearer's conditions (0-2)",
                    );
                }
            }
            3 => {
                if !(1..=3).contains(&p1) {
                    no("p1", "unknown proc trigger");
                }
                if p1 == 3 && matches!(cond, 5 | 6) {
                    no("cond", "a kill has no target HP");
                }
                if p2 <= 0 {
                    no("p2", "proc skill must be > 0");
                }
                if !(matches!(p3, 1..=15) || p3 == 100) {
                    no("p3", "proc skill level must be 1-15 or 100");
                }
                if !(1..=10_000).contains(&p4) {
                    no("p4", "proc chance must be 1-10000");
                }
            }
            4 => {
                if p1 != 1 {
                    no("p1", "an empowered hit only goes off on hit (p1 = 1)");
                }
                if p2 <= 0 {
                    no("p2", "empowered hit percent must be > 0");
                }
                if !(1..=10_000).contains(&p4) {
                    no("p4", "empowered hit chance must be 1-10000");
                }
            }
            5 => {
                if p1 <= 0 {
                    no(
                        "p1",
                        "poison skill must be > 0 (a monster skill, level 100)",
                    );
                }
                if !(1..=1000).contains(&p2) {
                    no("p2", "poison percent must be 1-1000");
                }
                if p3 != 0 {
                    no(
                        "p3",
                        "poison p3 must be 0 (the skill's keep time is the duration)",
                    );
                }
                if !(1..=10_000).contains(&p4) {
                    no("p4", "poison chance must be 1-10000");
                }
            }
            6 => {
                if !(2..=50).contains(&p1) {
                    no("p1", "streak hits must be 2-50");
                }
                if p2 <= 0 {
                    no("p2", "streak percent must be > 0");
                }
                if !(1..=3600).contains(&p3) {
                    no("p3", "streak duration must be 1-3600 s");
                }
            }
            _ => no(
                "kind",
                "kind must be 1 (ability), 2 (property), 3 (proc), 4 (empowered hit), 5 (poison) or 6 (streak)",
            ),
        }
        out
    });
    // The cooldown is the thirteenth column: kinds 3 to 5 need it at 0 or more.
    issues.extend(each_row(doc, ["kind", "p5"], |_, [kind, p5]| {
        let what = match kind {
            3 => "proc",
            4 => "empowered hit",
            5 => "poison",
            _ => return Vec::new(),
        };
        if p5 < 0 {
            vec![("p5", format!("{what} cooldown must be >= 0"))]
        } else {
            Vec::new()
        }
    }));
    issues
}

/// The rows `DBWeaponSkinData`'s loader drops (0x140059640).
fn skins(doc: &TableDocument, _: Option<&str>) -> Vec<Issue> {
    let mut seen = std::collections::HashSet::new();
    each_row(
        doc,
        ["skin", "type", "weapon", "weapon1"],
        |_, [skin, ty, weapon, weapon1]| {
            let mut out = Faults::new();
            if !(1..=i64::from(u32::MAX)).contains(&skin) {
                out.push((
                    "skin",
                    "the skin is 1 to 4294967295; the game drops this row".to_owned(),
                ));
            }
            if !matches!(ty, 1..=15 | 19 | 34) {
                out.push(("type", "the type is a weapon's, 1 to 15, or a shield's, 19 or 34; the game drops this row".to_owned()));
            }
            for (column, model) in [("weapon", weapon), ("weapon1", weapon1)] {
                if !(0..=0xFFFF).contains(&model) {
                    out.push((
                        column,
                        "a model is 0 to 65535; the game drops this row".to_owned(),
                    ));
                }
            }
            if !seen.insert((skin, ty)) {
                out.push((
                    "type",
                    format!("skin {skin} has two rows for type {ty}: the game keeps one"),
                ));
            }
            out
        },
    )
}

#[cfg(test)]
#[path = "ep8_sigils_tests.rs"]
mod tests;
