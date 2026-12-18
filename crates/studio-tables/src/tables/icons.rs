//! Item and skill icons as the client draws them: the atlas under `interface\icon` and the cell in it. Item
//! and skill icons, and item mall products' pictures, as the client picks them.
//!
//! [`item_icon`] is what every client shares; what only the studio's own tables have is in [`icon_in`].

use serde::Serialize;

use std::collections::HashMap;

use super::document::TableDocument;
use super::item_types::{base_item_type, has_added};
use super::path::{At, Step, resolve};
use crate::error::{FormatError, Result};
use crate::fb::{Schema, Table, Value};
use crate::sdata::fields::tables_of;

/// An icon: the atlas file under `interface\icon`, the file the client loads when that one stays empty,
/// the atlas grid and the cell. A cell can lie past the grid when the record asks for one
/// (the client computes it the same way).
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct IconCell {
    pub file: String,
    pub fallback: Option<String>,
    pub columns: u32,
    pub rows: u32,
    pub column: u32,
    pub row: u32,
}

/// `BackpackIconType` and `SkillBookIconType`.
const BACKPACK: u32 = 255;
const SKILL_BOOK: u32 = 200;

/// `ItemCategory`: the category an item type shares; any other type is its own low byte.
pub fn item_category(item_type: u32) -> u8 {
    match item_type {
        45 | 181 => 1,
        46 | 182 => 2,
        47 => 3,
        48 => 4,
        49 | 50 => 5,
        51 | 52 => 6,
        53 | 54 => 7,
        55 | 56 => 8,
        57 => 9,
        58 => 10,
        59 => 11,
        60 | 61 => 12,
        62 | 63 | 184 => 13,
        64 | 183 => 14,
        65 | 180 => 15,
        66 | 72 | 170 => 16,
        67 | 73 | 172 => 17,
        68 | 74 | 173 => 18,
        69 | 75 | 176 => 19,
        70 | 76 | 175 => 20,
        71 | 77 => 21,
        37 | 171 => 22,
        96 | 177 => 23,
        38 | 41 | 43 | 44 | 78 | 79 | 80 | 94 => 25,
        99 => 27,
        98 => 30,
        81 | 87 => 31,
        82 | 88 => 32,
        83 | 89 => 33,
        84 | 90 => 34,
        85 | 91 => 35,
        86 | 92 => 36,
        97 => 40,
        101..=103 => 100,
        // static_cast<uint8_t>(type).
        other => other as u8,
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Group {
    Sixteen,
    Eight,
    Four,
}

/// `LayoutGroup` (the original byte table), without the cosmetic slots.
fn layout_group(item_type: u32) -> Group {
    match item_type {
        25 | 38 | 41..=44 | 78..=80 | 94 | 100..=103 | 120 | 121 | 150..=154 => Group::Sixteen,
        27..=29 | 95 | 99 => Group::Eight,
        _ => Group::Four,
    }
}

/// `NumberedIconFile`: `0N.dds` / `N.dds`, the secondary atlas `10N.dds` / `1N.dds`.
fn numbered_file(secondary: bool, category: u8) -> String {
    format!("{}{category:02}.dds", if secondary { "1" } else { "" })
}

fn primary_fallback(category: u8) -> Option<&'static str> {
    match category {
        25 => Some("icon_somo.dds"),
        27 => Some("icon_quest.dds"),
        28 => Some("icon_quest2.dds"),
        30 => Some("icon_rapis.dds"),
        _ => None,
    }
}

/// `ResolveIconTexture` (with): the atlas and its fallback.
fn icon_texture(item_type: u32, secondary: bool) -> Option<(String, Option<&'static str>)> {
    let named = |file: &str| Some((file.to_owned(), None));
    let primary = |category| Some((numbered_file(false, category), primary_fallback(category)));
    match item_type {
        100 | 101 => named("icon_somo2.dds"),
        102 | 103 => named("icon_somo3.dds"),
        78..=80 => named("icon_somo1.dds"),
        42 => primary(25),
        99 => primary(28),
        95 => named("icon_rapis.dds"),
        120 => named("icon_pet.dds"),
        150..=154 => named("icon_DualLayer.dds"),
        121 => named("icon_wing.dds"),
        _ => match item_category(item_type) {
            category @ 1..=41 if secondary => named(&numbered_file(true, category)),
            category @ 1..=41 => primary(category),
            _ => None,
        },
    }
}

/// `ResolveItemIcon`: `record_icon` is the item's `icon` byte (Item.SData +0xB), ignored for the backpack and skill
/// books (a skill book's `id` picks its cell). `None` when the client draws no icon.
pub fn item_icon(item_type: u32, id: u32, record_icon: u8) -> Option<IconCell> {
    if item_type == BACKPACK {
        return Some(IconCell {
            file: "backpack.tga".to_owned(),
            fallback: None,
            columns: 1,
            rows: 1,
            column: 0,
            row: 0,
        });
    }
    let (mut item_type, mut index) = match (item_type, id) {
        (SKILL_BOOK, 1000..) => (102, i64::from(id) - 1000),
        (SKILL_BOOK, _) => (100, i64::from(id)),
        _ => (item_type, i64::from(record_icon) - 1),
    };
    // Cells are a quarter, an eighth or a sixteenth of the width, always a sixteenth of the height (341-382).
    let mut columns = 4;
    let mut secondary = false;
    if item_category(item_type) == 30 {
        columns = 8;
    } else if layout_group(item_type) == Group::Sixteen {
        columns = 16;
    } else {
        if layout_group(item_type) == Group::Eight {
            columns = 8;
            // EP8 keeps 95 (icon_rapis.dds); the other eight-column types fold onto the quest atlases (364-374).
            if item_type == 99 {
                item_type = 28;
            } else if item_type != 95 {
                item_type = 27;
            }
        }
        if index >= 100 {
            index -= 100;
            secondary = true;
        }
    }
    let (file, fallback) = icon_texture(item_type, secondary)?;
    // A negative column (icon byte 0) wraps onto the row's last cell (389-400).
    let (column, row) = if index < 0 {
        (index + columns, 0)
    } else {
        (index % columns, index / columns)
    };
    Some(IconCell {
        file,
        fallback: fallback.map(str::to_owned),
        columns: columns as u32,
        rows: 16,
        column: column as u32,
        row: row as u32,
    })
}

/// [`item_icon`] of an item of a table read through `schema`: an added type's from its base's atlas, and in the
/// studio's own tables the cosmetics', pets', mounts' and wings' own.
fn icon_in(schema: &Schema, key: u64, record_icon: u8) -> Option<IconCell> {
    let (own, id) = (u8::try_from(key >> 8).ok()?, (key & 0xFF) as u32);
    let of = |t| item_icon(u32::from(t), id, record_icon);
    let in_file = |file: &str| {
        of(120).map(|cell| IconCell {
            file: file.to_owned(),
            ..cell
        })
    };
    match base_item_type(schema, own) {
        // The newer Episode 8 client's own sheets, a type each, 32-pixel cells sixteen across like the pets'.
        140 => in_file("icon_140_sigil.dds"),
        t @ (201..=215 | 219 | 234) => in_file(&format!("icon_{t}_skin.dds")),
        base if !has_added(schema) => of(base),
        155..=169 | 251 => of(150),
        221 => of(121),
        123 => in_file("icon_123_pet.dds"),
        125 => in_file("icon_125_mount.dds"),
        base => of(base),
    }
}

/// `SkillIconForCode` and `SkillIconTextureName`: page `icon / 1000` (page 0
/// `icon_skill.tga`, page n `icon_skill{n+1}.dds`), cell `icon % 1000 - 1` clamped at 0, sixteen by sixteen.
pub fn skill_icon(icon: u16) -> IconCell {
    let page = icon / 1000;
    let cell = (icon % 1000).saturating_sub(1);
    IconCell {
        file: if page == 0 {
            "icon_skill.tga".to_owned()
        } else {
            format!("icon_skill{}.dds", page + 1)
        },
        fallback: None,
        columns: 16,
        rows: 16,
        column: u32::from(cell % 16),
        row: u32::from(cell / 16),
    }
}

/// `ItemMallIconForPicture` of the picture `icon - 1`:
/// page 0 `icon_somo2.dds`, from picture 1000 page 1 `icon_somo3.dds`,
/// sixteen by sixteen; a cell past the atlas wraps. Every product draws one, a bundle
/// its own.
pub fn mall_icon(icon: u32) -> IconCell {
    let picture = (icon as i32).wrapping_sub(1);
    let (file, cell) = if picture >= MALL_PAGE {
        ("icon_somo3.dds", picture - MALL_PAGE)
    } else {
        ("icon_somo2.dds", picture)
    };
    IconCell {
        file: file.to_owned(),
        fallback: None,
        columns: 16,
        rows: 16,
        column: cell.rem_euclid(16) as u32,
        row: (cell.max(0) / 16 % 16) as u32,
    }
}

/// The first picture of the item mall's second page.
const MALL_PAGE: i32 = 1000;

/// Which icon a list's rows show.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum IconRule {
    /// ITEM `items`: by the key's type and id and the `icon` byte.
    Item,
    /// SKIL `skills` and `npc_skills`: the first level's `icon`.
    SkillGroup,
    /// A skill's `levels`: each level's `icon`.
    SkillLevel,
    /// CASH `products`: the product's `icon`.
    Mall,
}

impl IconRule {
    /// The pages of 256 its picker turns: the skill pages the client loads and draws, the
    /// item mall's two; none for an item, whose type picks the atlas.
    fn pages(self) -> u32 {
        match self {
            IconRule::SkillLevel => 3,
            IconRule::Mall => 2,
            IconRule::Item | IconRule::SkillGroup => 0,
        }
    }

    /// The page the client draws `icon` from; `None` for a skill page it does not load.
    fn page_of(self, icon: u32) -> Option<u32> {
        match self {
            IconRule::Mall => Some(u32::from(mall_icon(icon).file == "icon_somo3.dds")),
            _ => Some(icon / 1000).filter(|p| *p < self.pages()),
        }
    }
}

/// The icon rule of the list at `list` in a document of `schema_id`; only items, skills and item mall products have
/// icons.
pub fn icon_rule(schema_id: &str, list: &[Step]) -> Option<IconRule> {
    let skills = |f: &str| f == "skills" || f == "npc_skills";
    match (schema_id, list) {
        ("ITEM", [Step::Field(f)]) if f == "items" => Some(IconRule::Item),
        ("SKIL", [Step::Field(f)]) if skills(f) => Some(IconRule::SkillGroup),
        ("SKIL", [Step::Field(f), Step::Index(_), Step::Field(l)])
            if skills(f) && l == "levels" =>
        {
            Some(IconRule::SkillLevel)
        }
        ("CASH", [Step::Field(f)]) if f == "products" => Some(IconRule::Mall),
        _ => None,
    }
}

/// The integer at `path` from `row`; an absent field reads its default.
fn integer(schema: &Schema, row: &Table, path: &[Step]) -> Option<u64> {
    let At::Slot(table, i) = resolve(schema, row, path).ok()? else {
        return None;
    };
    let field = schema.object(table.object).ok()?.fields.get(i)?;
    match table.fields.get(i).and_then(Option::as_ref) {
        Some(Value::Scalar(s)) => s.as_u64(),
        None => u64::try_from(field.default_integer).ok(),
        Some(_) => None,
    }
}

/// The icon of each row of an item table.
pub fn item_icons(doc: &TableDocument) -> Result<Vec<Option<IconCell>>> {
    let rows = tables_of(&doc.schema, &doc.root, "items")?;
    let icon = |row| row_icon(IconRule::Item, &doc.schema, row);
    Ok(rows.iter().map(icon).collect())
}

#[cfg(test)]
thread_local! {
    /// Row icons built on this thread: the view tests check that only a page's rows get one.
    pub(crate) static ROW_ICONS_BUILT: std::cell::Cell<usize> = const { std::cell::Cell::new(0) };
}

/// A row's icon by its list's rule: an item's key is `(type << 8) | id`; a skill group shows its first level's. A
/// skill icon past page 2 is none: the client loads three skill pages and draws nothing for a later one.
pub fn row_icon(rule: IconRule, schema: &Schema, row: &Table) -> Option<IconCell> {
    #[cfg(test)]
    ROW_ICONS_BUILT.with(|n| n.set(n.get() + 1));
    let f = |name: &str| Step::Field(name.to_owned());
    let skill = |path: &[Step]| {
        let icon = u16::try_from(integer(schema, row, path)?).ok()?;
        let drawn = IconRule::SkillLevel.page_of(u32::from(icon)).is_some();
        drawn.then(|| skill_icon(icon))
    };
    match rule {
        IconRule::Item => {
            let key = integer(schema, row, &[f("key")])?;
            let icon = u8::try_from(integer(schema, row, &[f("icon")])?).ok()?;
            icon_in(schema, key, icon)
        }
        IconRule::SkillGroup => skill(&[f("levels"), Step::Index(0), f("icon")]),
        IconRule::SkillLevel => skill(&[f("icon")]),
        IconRule::Mall => {
            let icon = integer(schema, row, &[f("icon")])?;
            Some(mall_icon(u32::try_from(icon).ok()?))
        }
    }
}

/// One icon value a row can take: its cell and the rows (named, up to three) whose icon is the same cell.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct IconChoice {
    pub value: u32,
    pub cell: IconCell,
    pub users: Vec<String>,
    pub more_users: usize,
}

/// What the icon picker offers for one row: its icon field, the current value, the page shown of how many (None and
/// 0 for items) and the choices.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct IconChoices {
    pub field: String,
    pub current: u32,
    pub page: Option<u32>,
    pub pages: u32,
    pub choices: Vec<IconChoice>,
}

/// How many other rows a choice names.
const USERS_NAMED: usize = 3;

/// The values `rows[row]`'s icon can take. Item: 1-255 for the row's type and id, then 0 (the wrap value), each
/// listed when its cell lies in its atlas and no earlier value reached that file and cell, and the current value
/// always. SkillLevel and Mall: one page of 256 (`page`, else the current icon's; a current icon on a page the client
/// does not draw opens page 0, and asking for such a page is refused) and the current value if it is on a drawn page.
/// `name` names a row for `users`.
pub fn icon_choices(
    rule: IconRule,
    schema: &Schema,
    rows: &[Table],
    row: usize,
    page: Option<u32>,
    name: &dyn Fn(&Table) -> Option<String>,
) -> Result<IconChoices> {
    let at = rows
        .get(row)
        .ok_or_else(|| FormatError::Invalid(format!("row {row} is not in the list")))?;
    let f = |n: &str| Step::Field(n.to_owned());
    let current = integer(schema, at, &[f("icon")]).and_then(|v| u32::try_from(v).ok());
    let (shown, candidates): (Option<u32>, Vec<u32>) = match rule {
        IconRule::SkillGroup => {
            return Err(FormatError::Invalid(
                "a skill's icon belongs to each of its levels: open its levels to pick one"
                    .to_owned(),
            ));
        }
        IconRule::Item => (None, (1..=255).chain(std::iter::once(0)).collect()),
        IconRule::SkillLevel | IconRule::Mall => {
            let page = match page {
                Some(p) if p >= rule.pages() => {
                    return Err(FormatError::Invalid(format!(
                        "the client draws icon pages 0 to {} only, not page {p}",
                        rule.pages() - 1
                    )));
                }
                Some(p) => p,
                None => current.and_then(|c| rule.page_of(c)).unwrap_or(0),
            };
            // The current icon off the shown page stays listed, unless the client does not draw its page.
            let own = current.filter(|c| rule.page_of(*c).is_some());
            let own = own
                .into_iter()
                .filter(|c| !(page * 1000 + 1..=page * 1000 + 256).contains(c));
            (
                Some(page),
                (page * 1000 + 1..=page * 1000 + 256).chain(own).collect(),
            )
        }
    };
    let current = current.unwrap_or(0);
    let cell_of = |table: &Table, value: u32| -> Option<IconCell> {
        match rule {
            IconRule::Item => {
                let key = integer(schema, table, &[Step::Field("key".to_owned())])?;
                icon_in(schema, key, u8::try_from(value).ok()?)
            }
            IconRule::Mall => Some(mall_icon(value)),
            _ => Some(skill_icon(u16::try_from(value).ok()?)),
        }
    };
    let same =
        |a: &IconCell, b: &IconCell| (&a.file, a.column, a.row) == (&b.file, b.column, b.row);
    // Who else reaches each cell, in row order: (file, column, row) -> (the first names, the count).
    let mut users: HashMap<(String, u32, u32), (Vec<String>, usize)> = HashMap::new();
    for other in rows
        .iter()
        .enumerate()
        .filter(|(i, _)| *i != row)
        .map(|(_, t)| t)
    {
        if let Some(c) = row_icon(rule, schema, other) {
            let entry = users.entry((c.file, c.column, c.row)).or_default();
            match name(other).filter(|_| entry.0.len() < USERS_NAMED) {
                Some(n) => entry.0.push(n),
                None => entry.1 += 1,
            }
        }
    }
    let mut seen: Vec<IconCell> = Vec::new();
    let mut choices = Vec::new();
    let mut push = |value: u32, cell: IconCell| {
        let (named, more) = users
            .get(&(cell.file.clone(), cell.column, cell.row))
            .cloned()
            .unwrap_or_default();
        choices.push(IconChoice {
            value,
            cell,
            users: named,
            more_users: more,
        });
    };
    for value in candidates {
        let Some(cell) = cell_of(at, value) else {
            continue;
        };
        let fresh = !seen.iter().any(|s| same(s, &cell));
        if fresh {
            seen.push(cell.clone());
        }
        // A page's cells are all different; items must lie inside their atlas.
        if value == current || (fresh && (shown.is_some() || cell.row < cell.rows)) {
            push(value, cell);
        }
    }
    Ok(IconChoices {
        field: "icon".to_owned(),
        current,
        page: shown,
        pages: rule.pages(),
        choices,
    })
}

/// Whether `file` names an atlas in the icon folder itself: no path, and nothing that leads out of the folder.
pub fn is_atlas_file(file: &str) -> bool {
    !matches!(file, "" | "." | "..") && !file.contains(['/', '\\', ':'])
}

/// The pack path of an atlas file: `interface\icon\<file>`.
pub fn atlas_path(file: &str) -> String {
    format!(r"interface\icon\{file}")
}

#[cfg(test)]
#[allow(clippy::unwrap_used)]
mod tests {
    use super::*;

    #[test]
    fn the_newer_clients_sigils_and_weapon_skins_have_sheets_of_their_own() {
        let schema = crate::tables::legacy_layout::schema().unwrap();
        let cell = |key: u64, icon| {
            let c = icon_in(&schema, key, icon).unwrap();
            (c.file, c.columns, c.column, c.row)
        };
        // Inferno Sigil I (icon 2) is the sheet's second cell, its "I".
        assert_eq!(
            cell((140 << 8) | 2, 2),
            ("icon_140_sigil.dds".to_owned(), 16, 1, 0)
        );
        assert_eq!(
            cell((214 << 8) | 2, 18),
            ("icon_214_skin.dds".to_owned(), 16, 1, 1)
        );
        assert_eq!(cell((234 << 8) | 1, 1).0, "icon_234_skin.dds");
    }

    #[test]
    fn item_icons_follow_the_client_layout_groups() {
        let cell = |t, id, i| {
            let c = item_icon(t, id, i).unwrap();
            (c.file, c.fallback, c.columns, c.column, c.row)
        };
        let s = |x: &str| x.to_owned();
        assert_eq!(cell(45, 1, 3), (s("01.dds"), None, 4, 2, 0));
        assert_eq!(cell(45, 1, 105), (s("101.dds"), None, 4, 0, 1));
        assert_eq!(cell(45, 1, 0), (s("01.dds"), None, 4, 3, 0)); // icon byte 0 wraps onto the row's last cell
        assert_eq!(
            cell(98, 1, 10),
            (s("30.dds"), Some(s("icon_rapis.dds")), 8, 1, 1)
        );
        assert_eq!(
            cell(99, 1, 1),
            (s("28.dds"), Some(s("icon_quest2.dds")), 8, 0, 0)
        );
        assert_eq!(cell(95, 1, 1), (s("icon_rapis.dds"), None, 8, 0, 0));
        assert_eq!(
            cell(25, 1, 105),
            (s("25.dds"), Some(s("icon_somo.dds")), 16, 8, 6)
        );
        assert_eq!(cell(150, 5, 20), (s("icon_DualLayer.dds"), None, 16, 3, 1));
        assert_eq!(cell(200, 1005, 0), (s("icon_somo3.dds"), None, 16, 5, 0));
        let bag = item_icon(255, 0, 0).unwrap();
        assert_eq!(
            (bag.file.as_str(), bag.columns, bag.rows),
            ("backpack.tga", 1, 1)
        );
        assert_eq!(item_icon(0, 0, 1), None);
    }

    #[test]
    fn skill_icons_take_a_page_and_a_cell_of_sixteen() {
        let a = skill_icon(1017);
        assert_eq!(
            (a.file.as_str(), a.columns, a.rows, a.column, a.row),
            ("icon_skill2.dds", 16, 16, 0, 1)
        );
        let b = skill_icon(3);
        assert_eq!((b.file.as_str(), b.column, b.row), ("icon_skill.tga", 2, 0));
        assert_eq!((skill_icon(0).column, skill_icon(0).row), (0, 0)); // the client clamps the cell at 0
    }

    /// `ItemMallIconForPicture` of `icon - 1`.
    #[test]
    fn mall_icons_wrap_as_the_client_draws_them() {
        let cell = |icon| {
            let c = mall_icon(icon);
            assert_eq!((c.columns, c.rows, c.fallback), (16, 16, None));
            (c.file, c.column, c.row)
        };
        let two = |column, row| ("icon_somo2.dds".to_owned(), column, row);
        let three = |column, row| ("icon_somo3.dds".to_owned(), column, row);
        assert_eq!(cell(1), two(0, 0));
        assert_eq!(cell(18), two(1, 1));
        assert_eq!(cell(0), two(15, 0)); // picture -1 wraps onto the first row's last cell
        assert_eq!(cell(257), two(0, 0)); // past the atlas, back to its top
        assert_eq!(cell(1000), two(7, 14)); // picture 999 is still the first page
        assert_eq!(cell(1001), three(0, 0));
        assert_eq!(cell(1256), three(15, 15));
    }

    #[test]
    fn icon_rules_cover_items_and_skills() {
        let f = |s: &str| Step::Field(s.to_owned());
        assert_eq!(icon_rule("ITEM", &[f("items")]), Some(IconRule::Item));
        assert_eq!(
            icon_rule("SKIL", &[f("npc_skills")]),
            Some(IconRule::SkillGroup)
        );
        assert_eq!(
            icon_rule("SKIL", &[f("skills"), Step::Index(4), f("levels")]),
            Some(IconRule::SkillLevel)
        );
        assert_eq!(icon_rule("CASH", &[f("products")]), Some(IconRule::Mall));
        let contents = [f("products"), Step::Index(0), f("items")];
        assert_eq!(icon_rule("CASH", &contents), None);
        assert_eq!(icon_rule("MONS", &[f("monsters")]), None);
    }

    use crate::fb::{BaseType, Field, Object, Scalar, Type, Vector};

    fn field(name: &str, base: BaseType, element: BaseType, id: u16) -> Field {
        Field {
            name: name.to_owned(),
            ty: Type {
                base,
                element,
                index: -1,
                fixed_length: 0,
            },
            id,
            offset: 4 + 2 * id,
            default_integer: 0,
            default_real: 0.0,
            deprecated: false,
            required: false,
            optional: false,
            padding: 0,
            order: None,
        }
    }

    fn schema_of(fields: Vec<Field>) -> Schema {
        let declared = (0..fields.len()).collect();
        Schema {
            objects: vec![Object {
                name: "Row".to_owned(),
                fields,
                is_struct: false,
                minalign: 1,
                bytesize: 0,
                declared,
            }],
            root_table: None,
            old_client: false,
            columns: Vec::new(),
        }
    }

    fn table(schema: &Schema, values: Vec<(&str, Value)>) -> Table {
        let obj = &schema.objects[0];
        let mut t = Table::new(0, obj.fields.len());
        for (name, value) in values {
            t.fields[obj.field_index(name).unwrap()] = Some(value);
        }
        t
    }

    fn items(rows: &[(u16, u8, &str)]) -> (Schema, Vec<Table>) {
        let schema = schema_of(vec![
            field("key", BaseType::UShort, BaseType::None, 0),
            field("icon", BaseType::UByte, BaseType::None, 1),
            field("name_text", BaseType::Vector, BaseType::UByte, 2),
        ]);
        let tables = rows
            .iter()
            .map(|&(key, icon, name)| {
                table(
                    &schema,
                    vec![
                        (
                            "key",
                            Value::Scalar(Scalar::new(BaseType::UShort, key.into())),
                        ),
                        (
                            "icon",
                            Value::Scalar(Scalar::new(BaseType::UByte, icon.into())),
                        ),
                        (
                            "name_text",
                            Value::Vector(Vector::Scalars {
                                base: BaseType::UByte,
                                bytes: name.bytes().collect(),
                            }),
                        ),
                    ],
                )
            })
            .collect();
        (schema, tables)
    }

    fn skill_levels(icons: &[u16]) -> (Schema, Vec<Table>) {
        let schema = schema_of(vec![field("icon", BaseType::UShort, BaseType::None, 0)]);
        let tables = icons
            .iter()
            .map(|&i| {
                table(
                    &schema,
                    vec![(
                        "icon",
                        Value::Scalar(Scalar::new(BaseType::UShort, i.into())),
                    )],
                )
            })
            .collect();
        (schema, tables)
    }

    /// The row's name: an item's `name_text`, else none.
    fn name(t: &Table) -> Option<String> {
        match t.fields.get(2)? {
            Some(Value::Vector(Vector::Scalars { bytes, .. })) => {
                Some(String::from_utf8_lossy(bytes).into_owned())
            }
            _ => None,
        }
    }

    #[test]
    fn icon_choices_list_each_reachable_cell_once() {
        let (schema, rows) = items(&[
            (0x2D01, 3, "Sword"),
            (0x2D02, 3, "Axe"),
            (0xB501, 3, "Club"),
        ]); // 181 shares category 1
        let c = icon_choices(IconRule::Item, &schema, &rows, 0, None, &name).unwrap();
        let values: Vec<u32> = c.choices.iter().map(|x| x.value).collect();
        assert_eq!(values.len(), 128);
        assert_eq!(
            (values[0], values[63], values[64], values[127]),
            (1, 64, 101, 164)
        );
        assert_eq!(c.current, 3);
        let three = c.choices.iter().find(|x| x.value == 3).unwrap();
        assert_eq!(three.users, vec!["Axe".to_owned(), "Club".to_owned()]);
        assert_eq!(three.more_users, 0);
    }

    #[test]
    fn icon_choices_keep_a_current_value_that_repeats_a_cell() {
        let (schema, rows) = items(&[(0x2D01, 0, "Sword")]);
        let values: Vec<u32> = icon_choices(IconRule::Item, &schema, &rows, 0, None, &name)
            .unwrap()
            .choices
            .iter()
            .map(|x| x.value)
            .collect();
        assert!(values.contains(&0) && values.contains(&4));
    }

    #[test]
    fn icon_choices_name_three_users_and_count_the_rest() {
        let list: Vec<(u16, u8, &str)> = vec![
            (0x2D01, 1, "A"),
            (0x2D02, 2, "B"),
            (0x2D03, 2, "C"),
            (0x2D04, 2, "D"),
            (0x2D05, 2, "E"),
            (0x2D06, 2, "F"),
        ];
        let (schema, rows) = items(&list);
        let c = icon_choices(IconRule::Item, &schema, &rows, 0, None, &name).unwrap();
        let two = c.choices.iter().find(|x| x.value == 2).unwrap();
        assert_eq!((two.users.len(), two.more_users), (3, 2));
    }

    #[test]
    fn skill_choices_cover_one_page() {
        let (schema, levels) = skill_levels(&[1017]);
        let c = icon_choices(IconRule::SkillLevel, &schema, &levels, 0, None, &name).unwrap();
        assert_eq!(
            (c.choices.len(), c.choices[0].value, c.choices[255].value),
            (256, 1001, 1256)
        );
        assert_eq!((c.page, c.pages), (Some(1), 3));
        assert_eq!(
            icon_choices(IconRule::SkillLevel, &schema, &levels, 0, Some(0), &name)
                .unwrap()
                .choices
                .len(),
            257
        );
        assert!(
            icon_choices(IconRule::SkillGroup, &schema, &levels, 0, None, &name)
                .unwrap_err()
                .to_string()
                .contains("levels")
        );
    }

    #[test]
    fn mall_choices_cover_one_of_two_pages_and_keep_the_current_value() {
        // The same field shape as a skill level's, one `icon`.
        let (schema, products) = skill_levels(&[1017, 1017, 300, 1000]);
        let choices = |row, page| {
            icon_choices(IconRule::Mall, &schema, &products, row, page, &|_| {
                Some("Pack".to_owned())
            })
        };
        let c = choices(0, None).unwrap();
        assert_eq!((c.page, c.pages, c.choices.len()), (Some(1), 2, 256));
        assert_eq!((c.choices[0].value, c.choices[255].value), (1001, 1256));
        assert_eq!(c.choices[16].users, ["Pack"]);
        // 300 is drawn (wrapped) from page 0, so it stays listed after the page's 256.
        let c = choices(2, None).unwrap();
        assert_eq!((c.page, c.choices.len()), (Some(0), 257));
        assert_eq!(c.choices[256].value, 300);
        assert_eq!(choices(3, None).unwrap().page, Some(0));
        assert!(choices(0, Some(2)).is_err());
    }

    #[test]
    fn skill_choices_never_offer_a_page_the_client_does_not_draw() {
        let (schema, levels) = skill_levels(&[3017]);
        // A current icon on page 3 opens page 0 and is not offered; asking for page 3 is refused.
        let c = icon_choices(IconRule::SkillLevel, &schema, &levels, 0, None, &name).unwrap();
        assert_eq!(
            (c.page, c.choices.len(), c.choices[0].value),
            (Some(0), 256, 1)
        );
        assert!(icon_choices(IconRule::SkillLevel, &schema, &levels, 0, Some(3), &name).is_err());
    }
}
