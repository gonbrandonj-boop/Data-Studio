//! `NPC\NpcQuest.SData`: 13 groups of NPCs (1 the merchants with a shop, 2
//! the gatekeepers with three gates), the quests each of the 65,536 items starts and ends, then the quests. An NPC is
//! found by its group and its place there, a quest by its place. The NPC actor table is a second reading of the same
//! NPCs.

use std::collections::HashMap;

use super::ep8::{with_nul, without_nul};
use super::fields::{
    Slot, bytes_of, count, cut, exactly, fill, get, int, int_of, list, list_of, new_row, object_of,
    put_text, read_int, set, set_int, set_list, set_structs, store, stored_string, structs_of,
    tables_of, take_text, write_int,
};
use super::item::sample;
use crate::binary::ByteReader;
use crate::error::{FormatError, Result};
use crate::fb::{Schema, Table, Value, Vector};
use crate::tables::text::CodePage;

const MAX_TEXT: usize = 65536;
const MAX_ROWS: u32 = 65535;
const GROUPS: usize = 13;
const MERCHANT: usize = 1;
const GATEKEEPER: usize = 2;
pub(crate) const GATES: usize = 3;
pub(crate) const ITEM_CELLS: usize = 256 * 256;
pub(crate) const RESULTS: usize = 6;
pub(crate) const NPC_TEXTS: usize = 4;
const QUEST: usize = 87;
const RESULT: usize = 33;
const NPC: usize = 20;
const GATE: usize = 18;
/// The places the game has for a merchant's goods and for the quests an NPC or an item starts or ends; it copies more
/// over what follows, unchecked: Episode 4 0x477F81, 0x477FCF, 0x47800D and 0x4785B3, Episode 5 0x47B55D and Episode 6
/// 0x48A684 (the same records), ps0032 0x4862AE, 0x4862D6, 0x486310, 0x4866E1 and 0x486707.
const ROOM: usize = 100;

/// `ReadNpc`. Only a merchant's record stores the byte at 3.
pub(crate) const NPC_SLOTS: &[(&str, Slot)] = &[
    ("type", int(0, 1)),
    ("template_id", int(1, 2)),
    ("merchant_subtype", int(3, 1)),
    ("model", int(4, 4)),
    ("movement_distance", int(8, 4)),
    ("movement_timing", int(12, 4)),
    ("country", int(16, 4)),
];
/// A gate's fixed values; its label is stored before the cost.
pub(crate) const GATE_SLOTS: &[(&str, Slot)] = &[
    ("map", int(0, 2)),
    ("x", int(2, 4)),
    ("y", int(6, 4)),
    ("z", int(10, 4)),
    ("base_cost", int(14, 4)),
];
pub(crate) const QUEST_SLOTS: &[(&str, Slot)] = &[
    ("minimum_level", int(0, 2)),
    ("maximum_level", int(2, 2)),
    ("faction", int(4, 1)),
    ("growth", int(5, 1)),
    ("male_allowed", int(6, 1)),
    ("female_allowed", int(7, 1)),
    ("job_allowed", list(8, 1, 6, 1)),
    ("hg", int(14, 2)),
    ("vg", int(16, 2)),
    ("cg", int(18, 1)),
    ("og", int(19, 1)),
    ("ig", int(20, 1)),
    ("previous_quest_id", int(21, 2)),
    ("party_flags", list(23, 1, 7, 1)),
    ("minimum_time", int(30, 4)),
    ("time", int(34, 4)),
    ("start_time", int(38, 4)),
    ("keep_time", int(42, 4)),
    ("receive_time", int(46, 4)),
    ("start_type", int(50, 1)),
    ("start_npc_type", int(51, 1)),
    ("start_npc_template_id", int(52, 2)),
    ("start_item_type", int(54, 1)),
    ("start_item_type_id", int(55, 1)),
    ("end_type", int(65, 1)),
    ("end_npc_type", int(66, 1)),
    ("end_npc_template_id", int(67, 2)),
    ("pvp_kills", int(78, 1)),
    ("required_mob_id1", int(79, 2)),
    ("required_mob_count1", int(81, 1)),
    ("required_mob_id2", int(82, 2)),
    ("required_mob_count2", int(84, 1)),
    ("result_type", int(85, 1)),
    ("result_user_select", int(86, 1)),
];
/// The quest's lists of three items, by where they start.
pub(crate) const QUEST_ITEMS: [(&str, usize); 2] = [("start_items", 56), ("required_items", 69)];
pub(crate) const RESULT_SLOTS: &[(&str, Slot)] = &[
    ("need_mob_id", int(0, 2)),
    ("need_mob_count", int(2, 1)),
    ("need_item_id", int(3, 1)),
    ("need_item_count", int(4, 1)),
    ("need_time", int(5, 4)),
    ("need_hg", int(9, 2)),
    ("need_vg", int(11, 2)),
    ("need_og", int(13, 1)),
    ("experience", int(14, 4)),
    ("gold", int(18, 4)),
    ("next_quest_id", int(31, 2)),
];
pub(crate) const REWARDS: (&str, usize) = ("reward_items", 22);
pub(crate) const ITEM: [&str; 3] = ["type", "type_id", "count"];
pub(crate) const SHOP: [&str; 2] = ["type", "type_id"];

/// The quests something starts and the ones it ends.
pub type Links = [Vec<u16>; 2];

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Gate {
    pub fixed: [u8; GATE],
    pub label: Vec<u8>,
}

/// An NPC; its texts (the name and the greeting) as stored.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct NpcRecord {
    pub fixed: [u8; NPC],
    pub texts: [Vec<u8>; 2],
    pub shop: Vec<[u8; 2]>,
    pub gates: Vec<Gate>,
    pub links: Links,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct QuestResult {
    pub fixed: [u8; RESULT],
    pub response: Vec<u8>,
}

/// A quest; its texts (the name, the description and the NPC's four) as stored.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct QuestRecord {
    pub id: u16,
    pub texts: [Vec<u8>; 2],
    pub fixed: [u8; QUEST],
    pub results: Vec<QuestResult>,
    pub npc_texts: Vec<Vec<u8>>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct NpcQuestFile {
    pub groups: Vec<Vec<NpcRecord>>,
    /// One per item (type * 256 + id).
    pub items: Vec<Links>,
    pub quests: Vec<QuestRecord>,
}

/// Every NPC's type and id, by group, and every quest's id.
pub(super) type Places = (Vec<Vec<[u8; 3]>>, Vec<u16>);

/// Where the texts of a body are: among the values, or in Episode 8's NpcQuestTrans, which may not be
/// at hand.
enum Texts<'a> {
    Within,
    Beside(ByteReader<'a>),
    Unread,
}

/// A body being read.
struct Source<'a> {
    r: ByteReader<'a>,
    texts: Texts<'a>,
}

impl Source<'_> {
    fn text(&mut self) -> Result<Vec<u8>> {
        let stored = match &mut self.texts {
            Texts::Within => take_text(&mut self.r)?,
            Texts::Beside(texts) => with_nul(&take_text(texts)?),
            Texts::Unread => Vec::new(),
        };
        if stored.len() > MAX_TEXT {
            return Err(FormatError::invalid("a text is longer than 65536 bytes"));
        }
        Ok(stored)
    }

    /// The count of a list whose rows have texts. NpcQuestTrans repeats it, and the client refuses another one (the
    /// client of 2026, 0x1400C9F40: each list's count is compared with the data file's, and the load fails on a
    /// difference; it reads both files from `data/NPC`, 0x14011B0C6).
    fn count(&mut self, width: usize) -> Result<usize> {
        let n = count(&mut self.r, MAX_ROWS, width)?;
        if let Texts::Beside(texts) = &mut self.texts {
            let texts = texts.u32()?;
            if texts as usize != n {
                return Err(FormatError::invalid(format!(
                    "NpcQuestTrans has {texts} rows where NpcQuest has {n}"
                )));
            }
        }
        Ok(n)
    }

    fn links(&mut self) -> Result<Links> {
        let mut one = || -> Result<Vec<u16>> {
            let n = count(&mut self.r, u32::MAX, 2)?;
            (0..n).map(|_| self.r.u16()).collect()
        };
        Ok([one()?, one()?])
    }

    fn npc(&mut self, group: usize) -> Result<NpcRecord> {
        let mut fixed = [0; NPC];
        fixed[..3].copy_from_slice(self.r.take(3)?);
        if group == MERCHANT {
            fixed[3] = self.r.u8()?;
        }
        fixed[4..].copy_from_slice(self.r.take(16)?);
        let texts = [self.text()?, self.text()?];
        let (mut shop, mut gates) = (Vec::new(), Vec::new());
        if group == MERCHANT {
            for _ in 0..count(&mut self.r, u32::MAX, 2)? {
                shop.push(self.r.array()?);
            }
        } else if group == GATEKEEPER {
            for _ in 0..GATES {
                let mut fixed = [0; GATE];
                fixed[..14].copy_from_slice(self.r.take(14)?);
                let label = self.text()?;
                fixed[14..].copy_from_slice(self.r.take(4)?);
                gates.push(Gate { fixed, label });
            }
        }
        Ok(NpcRecord {
            fixed,
            texts,
            shop,
            gates,
            links: self.links()?,
        })
    }

    fn quest(&mut self) -> Result<QuestRecord> {
        Ok(QuestRecord {
            id: self.r.u16()?,
            texts: [self.text()?, self.text()?],
            fixed: self.r.array()?,
            results: (0..RESULTS)
                .map(|_| {
                    Ok(QuestResult {
                        fixed: self.r.array()?,
                        response: self.text()?,
                    })
                })
                .collect::<Result<_>>()?,
            npc_texts: (0..NPC_TEXTS).map(|_| self.text()).collect::<Result<_>>()?,
        })
    }

    fn file(&mut self) -> Result<NpcQuestFile> {
        let mut groups = Vec::with_capacity(GROUPS);
        for group in 1..=GROUPS {
            let n = self.count(1)?;
            groups.push((0..n).map(|_| self.npc(group)).collect::<Result<_>>()?);
        }
        let items = (0..ITEM_CELLS)
            .map(|_| self.links())
            .collect::<Result<_>>()?;
        let n = self.count(2)?;
        Ok(NpcQuestFile {
            groups,
            items,
            quests: (0..n).map(|_| self.quest()).collect::<Result<_>>()?,
        })
    }
}

/// A body being written; its texts go among the values, or to NpcQuestTrans.
#[derive(Default)]
struct Target {
    out: Vec<u8>,
    texts: Option<Vec<u8>>,
}

impl Target {
    fn put(&mut self, bytes: &[u8]) {
        self.out.extend_from_slice(bytes);
    }

    fn text(&mut self, stored: &[u8]) {
        match &mut self.texts {
            None => put_text(&mut self.out, stored),
            Some(texts) => put_text(texts, &without_nul(stored)),
        }
    }

    fn count(&mut self, n: usize) {
        let n = (n as u32).to_le_bytes();
        self.put(&n);
        if let Some(texts) = &mut self.texts {
            texts.extend_from_slice(&n);
        }
    }

    fn links(&mut self, links: &Links) {
        for list in links {
            self.put(&(list.len() as u32).to_le_bytes());
            self.out.extend(list.iter().flat_map(|q| q.to_le_bytes()));
        }
    }

    fn file(mut self, file: &NpcQuestFile) -> Self {
        for (g, npcs) in file.groups.iter().enumerate() {
            self.count(npcs.len());
            for n in npcs {
                self.put(&n.fixed[..if g + 1 == MERCHANT { 4 } else { 3 }]);
                self.put(&n.fixed[4..]);
                for text in &n.texts {
                    self.text(text);
                }
                if g + 1 == MERCHANT {
                    self.put(&(n.shop.len() as u32).to_le_bytes());
                    self.out.extend(n.shop.iter().flatten());
                }
                for gate in &n.gates {
                    self.put(&gate.fixed[..14]);
                    self.text(&gate.label);
                    self.put(&gate.fixed[14..]);
                }
                self.links(&n.links);
            }
        }
        for links in &file.items {
            self.links(links);
        }
        self.count(file.quests.len());
        for q in &file.quests {
            self.put(&q.id.to_le_bytes());
            for text in &q.texts {
                self.text(text);
            }
            self.put(&q.fixed);
            for result in &q.results {
                self.put(&result.fixed);
                self.text(&result.response);
            }
            for text in &q.npc_texts {
                self.text(text);
            }
        }
        self
    }
}

impl NpcQuestFile {
    pub(super) fn places(&self) -> Places {
        let id = |n: &NpcRecord| [n.fixed[0], n.fixed[1], n.fixed[2]];
        (
            self.groups
                .iter()
                .map(|g| g.iter().map(id).collect())
                .collect(),
            self.quests.iter().map(|q| q.id).collect(),
        )
    }

    /// Reads a plain body; refused when anything runs past the data (trailing bytes are ignored).
    pub fn parse(plain: &[u8]) -> Result<Self> {
        Source {
            r: ByteReader::new(plain, "NpcQuest.SData"),
            texts: Texts::Within,
        }
        .file()
    }

    /// Whether `body` is Episode 8's, whose texts are in NpcQuestTrans.
    pub(super) fn is_ep8(body: &[u8]) -> bool {
        let mut source = Source {
            r: ByteReader::new(body, "NpcQuest.SData"),
            texts: Texts::Unread,
        };
        source.file().is_ok() && source.r.is_at_end()
    }

    pub fn write(&self) -> Vec<u8> {
        Target::default().file(self).out
    }

    /// Reads Episode 8's pair: the body without its texts, and NpcQuestTrans with them. Also gives what follows the last
    /// text, which the client ignores.
    pub(super) fn parse_ep8<'a>(body: &'a [u8], texts: &'a [u8]) -> Result<(Self, &'a [u8])> {
        let mut source = Source {
            r: ByteReader::new(body, "NpcQuest.SData"),
            texts: Texts::Beside(ByteReader::new(texts, "NpcQuestTrans")),
        };
        let file = source.file()?;
        if !source.r.is_at_end() {
            return Err(FormatError::invalid(
                "NpcQuest.SData has bytes after its last quest",
            ));
        }
        let read = match source.texts {
            Texts::Beside(texts) => texts.position(),
            _ => 0,
        };
        Ok((file, &texts[read..]))
    }

    /// Episode 8's pair: the body without its texts, and the texts.
    pub(super) fn write_ep8(&self) -> (Vec<u8>, Vec<u8>) {
        let target = Target {
            out: Vec::new(),
            texts: Some(Vec::new()),
        }
        .file(self);
        (target.out, target.texts.unwrap_or_default())
    }
}

/// `maximum_level` as the client reads it.
pub(crate) fn read_maximum(stored: u64) -> u64 {
    if stored == 60 || stored == 70 {
        80
    } else {
        stored
    }
}

/// Fills rows from stored records.
struct DocBuilder<'a> {
    schema: &'a Schema,
    page: CodePage,
    /// The client reads a stored 60 or 70 as 80 ([`read_maximum`]); Episode 4's and 5's files show what is stored,
    /// since their clients' reading is not known.
    raises: bool,
}

impl DocBuilder<'_> {
    fn row(&self, table: &str) -> Result<Table> {
        let object = object_of(self.schema, table)?;
        new_row(self.schema, object)
    }

    fn read(&self, stored: &[u8]) -> Vec<u8> {
        self.page.decode_lossy(cut(stored)).into_bytes()
    }

    fn text(&self, row: &mut Table, name: &str, stored: &[u8]) -> Result<()> {
        set(self.schema, row, name, Value::String(self.read(stored)))
    }

    fn rows(&self, row: &mut Table, name: &str, rows: Vec<Table>) -> Result<()> {
        set(self.schema, row, name, Value::Vector(Vector::Tables(rows)))
    }

    fn links(&self, row: &mut Table, links: &Links) -> Result<()> {
        for (name, list) in ["start_quests", "end_quests"].into_iter().zip(links) {
            let list: Vec<u64> = list.iter().copied().map(u64::from).collect();
            set_list(self.schema, row, name, &list)?;
        }
        Ok(())
    }

    fn items(&self, row: &mut Table, (name, at): (&str, usize), fixed: &[u8]) -> Result<()> {
        let items: [[u64; 3]; 3] =
            core::array::from_fn(|i| core::array::from_fn(|k| u64::from(fixed[at + i * 3 + k])));
        set_structs(self.schema, row, name, ITEM, &items)
    }

    fn npc(&self, key: u64, n: &NpcRecord) -> Result<Table> {
        let s = self.schema;
        let mut row = self.row("Npc")?;
        set_int(s, &mut row, "key", key)?;
        fill(s, &mut row, &n.fixed, NPC_SLOTS)?;
        self.text(&mut row, "name", &n.texts[0])?;
        self.text(&mut row, "greeting", &n.texts[1])?;
        let shop: Vec<[u64; 2]> = n.shop.iter().map(|i| i.map(u64::from)).collect();
        set_structs(s, &mut row, "shop_items", SHOP, &shop)?;
        let mut gates = Vec::with_capacity(n.gates.len());
        for g in &n.gates {
            let mut gate = self.row("Gate")?;
            fill(s, &mut gate, &g.fixed, GATE_SLOTS)?;
            self.text(&mut gate, "label", &g.label)?;
            gates.push(gate);
        }
        self.rows(&mut row, "gates", gates)?;
        self.links(&mut row, &n.links)?;
        Ok(row)
    }

    fn quest(&self, q: &QuestRecord) -> Result<Table> {
        let s = self.schema;
        let mut row = self.row("Quest")?;
        set_int(s, &mut row, "id", u64::from(q.id))?;
        self.text(&mut row, "name", &q.texts[0])?;
        self.text(&mut row, "description", &q.texts[1])?;
        fill(s, &mut row, &q.fixed, QUEST_SLOTS)?;
        if self.raises {
            let maximum = read_maximum(read_int(&q.fixed, 2, 2));
            set_int(s, &mut row, "maximum_level", maximum)?;
        }
        for list in QUEST_ITEMS {
            self.items(&mut row, list, &q.fixed)?;
        }
        let mut results = Vec::with_capacity(RESULTS);
        for r in &q.results {
            let mut result = self.row("QuestResult")?;
            fill(s, &mut result, &r.fixed, RESULT_SLOTS)?;
            self.items(&mut result, REWARDS, &r.fixed)?;
            self.text(&mut result, "response", &r.response)?;
            results.push(result);
        }
        self.rows(&mut row, "results", results)?;
        let items = q.npc_texts.iter().map(|t| self.read(t)).collect();
        let texts = Vector::Strings {
            items,
            at: Vec::new(),
        };
        set(s, &mut row, "npc_texts", Value::Vector(texts))?;
        Ok(row)
    }
}

/// Each NPC with its key (`NpcKey`: the group, then its place there from 1).
fn keyed(file: &NpcQuestFile) -> impl Iterator<Item = (u64, &NpcRecord)> {
    file.groups.iter().zip(1u64..).flat_map(|(npcs, group)| {
        npcs.iter()
            .zip(1u64..)
            .map(move |(n, place)| (group << 16 | place, n))
    })
}

/// The `NpcQuestTable` of `file`, which holds every field.
pub(crate) fn to_doc(file: &NpcQuestFile, schema: &Schema, page: CodePage) -> Result<Table> {
    to_doc_as(file, schema, page, true)
}

/// [`to_doc`]; `raises` false shows each maximum level as stored ([`DocBuilder::raises`]).
pub(crate) fn to_doc_as(
    file: &NpcQuestFile,
    schema: &Schema,
    page: CodePage,
    raises: bool,
) -> Result<Table> {
    let build = DocBuilder {
        schema,
        page,
        raises,
    };
    let npcs = keyed(file)
        .map(|(key, n)| build.npc(key, n))
        .collect::<Result<_>>()?;
    let mut links = Vec::new();
    for (key, link) in (0u64..).zip(&file.items) {
        if link.iter().any(|l| !l.is_empty()) {
            let mut row = build.row("ItemQuestLink")?;
            set_int(schema, &mut row, "key", key)?;
            build.links(&mut row, link)?;
            links.push(row);
        }
    }
    let quests = file
        .quests
        .iter()
        .map(|q| build.quest(q))
        .collect::<Result<_>>()?;
    let mut root = build.row("NpcQuestTable")?;
    build.rows(&mut root, "npcs", npcs)?;
    build.rows(&mut root, "item_links", links)?;
    build.rows(&mut root, "quests", quests)?;
    set_list(schema, &mut root, "partial_reason", &[])?;
    Ok(root)
}

/// Refuses a list of more than [`ROOM`] lines in `now`, unless `was`, the file it is saved over, had as many for that
/// NPC (found by its place or its name) or item already.
pub(super) fn room(now: &NpcQuestFile, was: &NpcQuestFile) -> Result<()> {
    let fits = |who: &dyn Fn() -> String, does: [&str; 2], n: usize, had: usize| {
        if n <= ROOM.max(had) {
            return Ok(());
        }
        let [verb, things] = does;
        Err(FormatError::invalid(format!(
            "{} would {verb} {n} {things}, and the game has room for {ROOM}: more of them can make it crash. Take out {}, \
             then save again",
            who(),
            n - ROOM.max(had)
        )))
    };
    let quests = [["start", "quests"], ["end", "quests"]];
    for (group, (npcs, before)) in now.groups.iter().zip(&was.groups).enumerate() {
        let counts = |n: &NpcRecord| [n.shop.len(), n.links[0].len(), n.links[1].len()];
        let longer = |a: [usize; 3], b: [usize; 3]| core::array::from_fn(|i| a[i].max(b[i]));
        // Of NPCs that share a name the longest counts: one that moved is not told from its namesake.
        let mut named: HashMap<&[u8], [usize; 3]> = HashMap::new();
        for npc in before {
            let had = named.entry(cut(&npc.texts[0])).or_default();
            *had = longer(*had, counts(npc));
        }
        for (place, npc) in npcs.iter().enumerate() {
            let here = before.get(place).map(counts).unwrap_or_default();
            let name = named.get(cut(&npc.texts[0])).copied();
            let had = longer(here, name.unwrap_or_default());
            let who = || format!("NPC {}:{}", group + 1, place + 1);
            let does = [["sell", "goods"], quests[0], quests[1]];
            for (does, (n, had)) in does.into_iter().zip(counts(npc).into_iter().zip(had)) {
                fits(&who, does, n, had)?;
            }
        }
    }
    for (key, (links, had)) in now.items.iter().zip(&was.items).enumerate() {
        let who = || format!("item {}:{}", key >> 8, key & 0xFF);
        for (i, does) in quests.into_iter().enumerate() {
            fits(&who, does, links[i].len(), had[i].len())?;
        }
    }
    Ok(())
}

fn npc_name(key: u64) -> String {
    format!("{}:{}", key >> 16, key & 0xFFFF)
}

/// Writes stored records from rows, collecting what could not be written exactly.
struct Uncook<'a> {
    schema: &'a Schema,
    page: CodePage,
    /// Where a text has a character the code page lacks.
    lossy: Vec<String>,
    /// As [`DocBuilder::raises`]: false writes each maximum level as it is.
    raises: bool,
}

impl Uncook<'_> {
    fn stored(&mut self, text: &[u8], base: Option<&[u8]>, at: &str) -> Result<Vec<u8>> {
        let stored = stored_string(self.page, text, base, || at.to_owned(), &mut self.lossy);
        if stored.len() > MAX_TEXT {
            return Err(FormatError::invalid(format!(
                "{at}: a text is longer than 65536 bytes"
            )));
        }
        Ok(stored)
    }

    fn text(
        &mut self,
        row: &Table,
        name: &str,
        base: Option<&Vec<u8>>,
        at: &str,
    ) -> Result<Vec<u8>> {
        let text = bytes_of(self.schema, row, name)?;
        self.stored(&text, base.map(Vec::as_slice), at)
    }

    fn links(&self, row: &Table) -> Result<Links> {
        let one = |name| -> Result<Vec<u16>> {
            let list = list_of(self.schema, row, name)?;
            Ok(list.into_iter().map(|q| q as u16).collect())
        };
        Ok([one("start_quests")?, one("end_quests")?])
    }

    fn items(&self, row: &Table, (name, at): (&str, usize), fixed: &mut [u8]) -> Result<()> {
        let items = structs_of(self.schema, row, name, ITEM)?;
        exactly(name, items.len(), 3)?;
        for (raw, item) in fixed[at..at + 9].iter_mut().zip(items.iter().flatten()) {
            *raw = *item as u8;
        }
        Ok(())
    }

    fn npc(
        &mut self,
        group: usize,
        row: &Table,
        base: Option<&NpcRecord>,
        at: &str,
    ) -> Result<NpcRecord> {
        let s = self.schema;
        let refuse = |why: &str| Err(FormatError::invalid(format!("{at}: {why}")));
        let mut fixed = [0; NPC];
        store(s, row, &mut fixed, NPC_SLOTS)?;
        let shop: Vec<[u8; 2]> = structs_of(s, row, "shop_items", SHOP)?
            .into_iter()
            .map(|i| i.map(|v| v as u8))
            .collect();
        if group != MERCHANT && (fixed[3] != 0 || !shop.is_empty()) {
            return refuse(
                "only a merchant (group 1) has a merchant subtype and a shop in NpcQuest.SData",
            );
        }
        let rows = tables_of(s, row, "gates")?;
        if rows.len() != if group == GATEKEEPER { GATES } else { 0 } {
            return refuse(
                "a gatekeeper (group 2) has three gates in NpcQuest.SData, any other NPC none",
            );
        }
        let mut gates = Vec::with_capacity(rows.len());
        for (i, gate) in rows.iter().enumerate() {
            let mut fixed = [0; GATE];
            store(s, gate, &mut fixed, GATE_SLOTS)?;
            let label = base.and_then(|b| b.gates.get(i)).map(|g| &g.label);
            let label = self.text(gate, "label", label, at)?;
            gates.push(Gate { fixed, label });
        }
        Ok(NpcRecord {
            fixed,
            texts: [
                self.text(row, "name", base.map(|b| &b.texts[0]), at)?,
                self.text(row, "greeting", base.map(|b| &b.texts[1]), at)?,
            ],
            shop,
            gates,
            links: self.links(row)?,
        })
    }

    fn quest(&mut self, row: &Table, base: Option<&QuestRecord>, at: &str) -> Result<QuestRecord> {
        let s = self.schema;
        let mut fixed = [0; QUEST];
        store(s, row, &mut fixed, QUEST_SLOTS)?;
        for list in QUEST_ITEMS {
            self.items(row, list, &mut fixed)?;
        }
        if let Some(maximum) = base.map(|b| read_int(&b.fixed, 2, 2))
            && self.raises
            && read_maximum(maximum) == read_int(&fixed, 2, 2)
        {
            write_int(&mut fixed, 2, 2, maximum);
        }
        let rows = tables_of(s, row, "results")?;
        exactly("results", rows.len(), RESULTS)?;
        let mut results = Vec::with_capacity(RESULTS);
        for (i, result) in rows.iter().enumerate() {
            let mut fixed = [0; RESULT];
            store(s, result, &mut fixed, RESULT_SLOTS)?;
            self.items(result, REWARDS, &mut fixed)?;
            let response =
                self.text(result, "response", base.map(|b| &b.results[i].response), at)?;
            results.push(QuestResult { fixed, response });
        }
        let texts = match get(s, row, "npc_texts")? {
            Some(Value::Vector(Vector::Strings { items, .. })) => items.as_slice(),
            _ => &[],
        };
        exactly("npc_texts", texts.len(), NPC_TEXTS)?;
        let mut npc_texts = Vec::with_capacity(NPC_TEXTS);
        for (i, text) in texts.iter().enumerate() {
            npc_texts.push(self.stored(text, base.map(|b| b.npc_texts[i].as_slice()), at)?);
        }
        Ok(QuestRecord {
            id: int_of(s, row, "id")? as u16,
            texts: [
                self.text(row, "name", base.map(|b| &b.texts[0]), at)?,
                self.text(row, "description", base.map(|b| &b.texts[1]), at)?,
            ],
            fixed,
            results,
            npc_texts,
        })
    }
}

/// NpcQuest.SData for the table document `root`. A text `base` reads the same at its place keeps its stored bytes, and a
/// maximum level it reads the same keeps its stored number. Refused: an NPC whose key is not its place in its group.
pub(crate) fn from_doc(
    schema: &Schema,
    root: &Table,
    base: Option<&NpcQuestFile>,
    page: CodePage,
    notes: &mut Vec<String>,
) -> Result<NpcQuestFile> {
    from_doc_as(schema, root, base, page, notes, true)
}

/// [`from_doc`]; `raises` false writes each maximum level as it is ([`DocBuilder::raises`]).
pub(crate) fn from_doc_as(
    schema: &Schema,
    root: &Table,
    base: Option<&NpcQuestFile>,
    page: CodePage,
    notes: &mut Vec<String>,
    raises: bool,
) -> Result<NpcQuestFile> {
    let mut out = Uncook {
        schema,
        page,
        lossy: Vec::new(),
        raises,
    };
    let mut npcs = std::collections::BTreeMap::new();
    for row in tables_of(schema, root, "npcs")? {
        let key = int_of(schema, row, "key")?;
        if npcs.insert(key, row).is_some() {
            return Err(FormatError::invalid(format!(
                "NPC {} is there twice",
                npc_name(key)
            )));
        }
    }
    let mut groups = vec![Vec::new(); GROUPS];
    for (key, row) in npcs {
        let (group, place) = ((key >> 16) as usize, (key & 0xFFFF) as usize);
        let npcs = match group.checked_sub(1).and_then(|g| groups.get_mut(g)) {
            Some(npcs) if npcs.len() + 1 == place => npcs,
            _ => {
                return Err(FormatError::invalid(format!(
                    "NPC {} (group:place) does not follow the one before it: NpcQuest.SData finds an NPC by its place \
                     in groups 1 to 13, so a group has no gaps",
                    npc_name(key)
                )));
            }
        };
        let previous = base.and_then(|b| b.groups[group - 1].get(place - 1));
        npcs.push(out.npc(group, row, previous, &format!("NPC {}", npc_name(key)))?);
    }
    let mut items = vec![Links::default(); ITEM_CELLS];
    let mut linked = std::collections::HashSet::new();
    for row in tables_of(schema, root, "item_links")? {
        let key = int_of(schema, row, "key")?;
        match items.get_mut(key as usize) {
            Some(place) if linked.insert(key) => *place = out.links(row)?,
            _ => {
                return Err(FormatError::invalid(format!(
                    "item_links: key {key} is there twice, or is not 16-bit"
                )));
            }
        }
    }
    let rows = tables_of(schema, root, "quests")?;
    if rows.len() > MAX_ROWS as usize {
        return Err(FormatError::invalid("more than 65535 quests"));
    }
    let mut quests = Vec::with_capacity(rows.len());
    let (mut raised, mut open) = (Vec::new(), 0);
    for (i, row) in rows.iter().enumerate() {
        let previous = base.and_then(|b| b.quests.get(i));
        let quest = out.quest(row, previous, &format!("quest {}", i + 1))?;
        let maximum = int_of(schema, row, "maximum_level")?;
        if raises && read_maximum(maximum) != maximum {
            raised.push((i + 1).to_string());
        }
        open += usize::from(raises && maximum == 80 && previous.is_none());
        quests.push(quest);
    }
    if !raised.is_empty() {
        notes.push(format!(
            "quests {}: the client reads a maximum level of 60 or 70 in NpcQuest.SData as 80",
            sample(&raised)
        ));
    }
    if open > 0 {
        notes.push(format!(
            "{open} quests have a maximum level of 80, which the client also reads from a stored 60 or 70; 80 is written \
             (give a base NpcQuest.SData to keep its numbers)"
        ));
    }
    if !out.lossy.is_empty() {
        out.lossy.dedup();
        notes.push(format!(
            "{}: a character has no form in the code page and was written as ?",
            sample(&out.lossy)
        ));
    }
    let reason = bytes_of(schema, root, "partial_reason")?;
    if !reason.is_empty() {
        notes.push(format!(
            "the table itself was made from a partly read file: {}",
            String::from_utf8_lossy(&reason)
        ));
    }
    Ok(NpcQuestFile {
        groups,
        items,
        quests,
    })
}
