//! `Character\KillStatus.SData`: a signed record count, then 25-byte records of a
//! country, a blessing value, an index and six bonuses of a type and a value. A country's levels are its records in
//! file order from level 1; the client gives each level the highest value of each bonus up to it, and the table document
//! holds those values, with an empty level 0.

use super::fields::{
    exactly, int_of, list_of, new_row, object_of, read_int, set, set_int, set_list, tables_of,
    write_int,
};
use super::item::sample;
use crate::binary::ByteReader;
use crate::error::{FormatError, Result};
use crate::fb::{Schema, Table, Value, Vector};

pub const RECORD: usize = 25;
const RECORD_LIMIT: usize = 0x7800 / 0x3C;
const COUNTRY_SLOTS: usize = 256;
const BONUS_TYPES: usize = 0x1C;
const COUNTRIES: usize = 2;
/// Where the six bonuses (a type byte and a value word) start in a record.
const PAIRS: usize = 7;

type Bonuses = [u64; BONUS_TYPES];

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct KillStatusFile {
    pub records: Vec<[u8; RECORD]>,
}

impl KillStatusFile {
    /// Reads a plain body as `DecodeKillStatus` does: a count of 0 or less has no records, trailing bytes are ignored.
    pub fn parse(plain: &[u8]) -> Result<Self> {
        let mut r = ByteReader::new(plain, "KillStatus.SData");
        let count = usize::try_from(r.u32()? as i32).unwrap_or(0);
        if count > RECORD_LIMIT {
            return Err(FormatError::invalid(format!(
                "{count} records: the client holds {RECORD_LIMIT}"
            )));
        }
        let mut held = [1; COUNTRIES];
        let mut records = Vec::with_capacity(count);
        for i in 0..count {
            let record = r.array::<RECORD>()?;
            let levels = held.get_mut(usize::from(record[0])).ok_or_else(|| {
                FormatError::invalid(format!("record {i} has country {}, not 0 or 1", record[0]))
            })?;
            *levels += 1;
            if *levels > COUNTRY_SLOTS {
                return Err(FormatError::invalid(
                    "more than 255 records for one country",
                ));
            }
            records.push(record);
        }
        Ok(Self { records })
    }

    pub fn write(&self) -> Vec<u8> {
        let mut out = (self.records.len() as u32).to_le_bytes().to_vec();
        out.extend(self.records.iter().flatten());
        out
    }
}

/// The bonuses a level has after `record`, from the ones `before` it. Within a record a repeated type keeps its last
/// value, and a type the client has no slot for is ignored.
fn after(before: &Bonuses, record: &[u8; RECORD]) -> Bonuses {
    let mut own = [0; BONUS_TYPES];
    for pair in record[PAIRS..].as_chunks::<3>().0 {
        let kind = usize::from(pair[0]);
        if kind != 0 && kind < BONUS_TYPES {
            own[kind] = read_int(pair, 1, 2);
        }
    }
    core::array::from_fn(|t| before[t].max(own[t]))
}

/// The `KillStatusTable` of `file`.
pub(crate) fn to_doc(file: &KillStatusFile, schema: &Schema) -> Result<Table> {
    let level = object_of(schema, "KillStatusLevel")?;
    let new_level = |slot: usize, bless: u64, index: u64, bonuses: &Bonuses| -> Result<Table> {
        let mut row = new_row(schema, level)?;
        set_int(schema, &mut row, "slot", slot as u64)?;
        set_int(schema, &mut row, "bless_value", bless)?;
        set_int(schema, &mut row, "index", index)?;
        set_list(schema, &mut row, "bonuses", bonuses)?;
        Ok(row)
    };
    let mut countries = Vec::with_capacity(COUNTRIES);
    for country in 0..COUNTRIES {
        let mut bonuses = [0; BONUS_TYPES];
        let mut levels = vec![new_level(0, 0, 0, &bonuses)?];
        for record in file.records.iter().filter(|r| usize::from(r[0]) == country) {
            bonuses = after(&bonuses, record);
            let (bless, index) = (read_int(record, 1, 4), read_int(record, 5, 2));
            levels.push(new_level(levels.len(), bless, index, &bonuses)?);
        }
        let mut row = new_row(schema, object_of(schema, "KillStatusCountry")?)?;
        let levels = Value::Vector(Vector::Tables(levels));
        set(schema, &mut row, "levels", levels)?;
        countries.push(row);
    }
    let mut root = new_row(schema, object_of(schema, "KillStatusTable")?)?;
    let countries = Value::Vector(Vector::Tables(countries));
    set(schema, &mut root, "countries", countries)?;
    Ok(root)
}

/// A record's six bonuses that give `now` after `before`: the raised ones first, then (as room allows) the others the
/// level has, so a reader that does not keep the highest value sees them too. `None`: more than six are raised.
fn pairs(before: &Bonuses, now: &Bonuses) -> Option<(Vec<usize>, bool)> {
    let held = (1..BONUS_TYPES).filter(|&t| now[t] != 0);
    let (raised, kept): (Vec<_>, Vec<_>) = held.partition(|&t| now[t] > before[t]);
    let all = raised.len() + kept.len() <= 6;
    (raised.len() <= 6).then(|| {
        let mut chosen: Vec<usize> = raised.into_iter().chain(kept).take(6).collect();
        chosen.sort_unstable();
        (chosen, all)
    })
}

/// KillStatus.SData for the table document `root`. A record of `base` that gives its level the same bonuses keeps
/// them as stored, and the base's record order is kept. Refused: what the file cannot say (a bonus lower than the
/// level before, more than six raised at once, a value over 65535, a level 0 that is not empty, a level out of its
/// place).
pub(crate) fn from_doc(
    schema: &Schema,
    root: &Table,
    base: Option<&KillStatusFile>,
    notes: &mut Vec<String>,
) -> Result<KillStatusFile> {
    let held = tables_of(schema, root, "countries")?;
    exactly("countries", held.len(), COUNTRIES)?;
    let mut partial = Vec::new();
    let mut countries = Vec::with_capacity(COUNTRIES);
    for (c, country) in held.iter().enumerate() {
        let previous: Vec<_> = base
            .map(|b| b.records.iter().filter(|r| usize::from(r[0]) == c))
            .into_iter()
            .flatten()
            .collect();
        let mut records = Vec::new();
        let mut before = [0; BONUS_TYPES];
        for (slot, level) in tables_of(schema, country, "levels")?.iter().enumerate() {
            let refuse =
                |why: String| FormatError::invalid(format!("country {c}, level {slot}: {why}"));
            let bonuses = list_of(schema, level, "bonuses")?;
            exactly("bonuses", bonuses.len(), BONUS_TYPES)?;
            let now: Bonuses = core::array::from_fn(|t| bonuses[t]);
            let (bless, index) = (
                int_of(schema, level, "bless_value")?,
                int_of(schema, level, "index")?,
            );
            if int_of(schema, level, "slot")? != slot as u64 {
                return Err(refuse("its slot is not its place in the list".to_owned()));
            }
            if slot == 0 {
                if bless != 0 || index != 0 || now != before {
                    return Err(refuse(
                        "KillStatus.SData has no level 0, so it must be empty".to_owned(),
                    ));
                }
                continue;
            }
            if now[0] != 0 || index > 0xFFFF || now.iter().any(|&v| v > 0xFFFF) {
                return Err(refuse("a bonus of type 0 or a value over 65535".to_owned()));
            }
            if let Some(t) = (1..BONUS_TYPES).find(|&t| now[t] < before[t]) {
                return Err(refuse(format!(
                    "bonus {t} is {}, lower than {} the level before; the client keeps the highest value so far",
                    now[t], before[t]
                )));
            }
            let mut record = [0; RECORD];
            record[0] = c as u8;
            write_int(&mut record, 1, 4, bless);
            write_int(&mut record, 5, 2, index);
            match previous.get(slot - 1) {
                Some(p) if after(&before, p) == now => record[PAIRS..].copy_from_slice(&p[PAIRS..]),
                _ => {
                    let (chosen, all) = pairs(&before, &now)
                        .ok_or_else(|| refuse("more than six bonuses rise at once".to_owned()))?;
                    if !all {
                        partial.push(format!("{c}:{slot}"));
                    }
                    for (pair, t) in record[PAIRS..]
                        .as_chunks_mut::<3>()
                        .0
                        .iter_mut()
                        .zip(chosen)
                    {
                        pair[0] = t as u8;
                        write_int(pair, 1, 2, now[t]);
                    }
                }
            }
            before = now;
            records.push(record);
        }
        countries.push(records.into_iter());
    }
    if !partial.is_empty() {
        notes.push(format!(
            "levels {} (country:level) have more than six bonuses: a record holds six, so some the level only keeps from \
             the one before are not repeated in it (the client reads the same values)",
            sample(&partial)
        ));
    }
    let order = base.map_or(&[][..], |b| &b.records);
    let mut records: Vec<_> = order
        .iter()
        .filter_map(|r| countries[usize::from(r[0])].next())
        .collect();
    records.extend(countries.into_iter().flatten());
    // The written file is read back, which also checks the client's limits.
    KillStatusFile::parse(&KillStatusFile { records }.write())
}
