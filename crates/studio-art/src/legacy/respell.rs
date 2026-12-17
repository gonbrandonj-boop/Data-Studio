//! A raw clip (`.ANI`), effect (`.EFT`) or `.Seff` in another of its forms, as new bytes: only the signature or format
//! number and the words one form has and the other has not are put in or taken out, where the client's reader walks
//! over them, so every other byte stays as it was. Both files are read by the client's reader: the one given, and the
//! one made before it is given back.

use super::{ani, effect};
use crate::effect::seff::SEFF_SLOT_COUNT;
use crate::error::{FormatError, Result};
use crate::sdata::episode::Lost;

/// New bytes; a line for each kind of value the form cannot hold, and for each it needs and the file had not; and
/// notes on how the client plays the other form.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Respelled {
    pub bytes: Vec<u8>,
    pub lost: Vec<String>,
    pub filled: Vec<String>,
    pub notes: Vec<String>,
}

fn refuse(words: impl Into<String>) -> FormatError {
    FormatError::invalid(words)
}

fn already(form: &str) -> FormatError {
    refuse(format!("It is {form} already: nothing to change"))
}

/// The refusal of a file made that its own reader refuses.
fn unread(form: &str, why: impl std::fmt::Display) -> FormatError {
    refuse(format!(
        "The {form} file would not be read by the client ({why}): nothing was made"
    ))
}

/// `head`, then `bytes` from `from` on, with the `cut` bytes at each of `spots` replaced by `fill` zeros.
fn splice(
    bytes: &[u8],
    head: &[u8],
    from: usize,
    spots: &[usize],
    cut: usize,
    fill: usize,
) -> Vec<u8> {
    let mut out = Vec::with_capacity(head.len() + bytes.len() + fill * spots.len());
    out.extend_from_slice(head);
    let mut at = from;
    for &spot in spots {
        out.extend_from_slice(&bytes[at..spot]);
        out.resize(out.len() + fill, 0);
        at = spot + cut;
    }
    out.extend_from_slice(&bytes[at..]);
    out
}

/// One line of a list: `what`, and the `unit`s it is about (no `rows`: their number alone).
fn line(what: &str, unit: &'static str, count: usize, rows: Vec<String>) -> Option<String> {
    let what = what.to_owned();
    let lost = Lost {
        what,
        count,
        rows,
        unit,
    };
    (count > 0).then(|| lost.line())
}

/// A clip with the `ANI_V2` signature (`v2`) or with none. Every key is kept; the signature alone says how many frames
/// back the client looks for a key, 1 or 2. With two frames or more
/// between a bone's keys both find the same key, so only bones with keys one frame apart can move otherwise.
pub fn clip(bytes: &[u8], v2: bool) -> Result<Respelled> {
    let form = if v2 {
        "ANI_V2"
    } else {
        "a clip with no signature"
    };
    let wanted = if v2 { 1 } else { 2 };
    let read = ani::read(bytes)?;
    if read.key_offset == wanted {
        return Err(already(form));
    }
    let out = if v2 {
        splice(bytes, b"ANI_V2", 0, &[], 0, 0)
    } else {
        splice(bytes, b"", 6, &[], 0, 0)
    };
    // Without its signature, a clip whose first frame spells one again would be read as that form.
    match ani::read(&out) {
        Ok(made) if made.key_offset == wanted => {}
        Ok(_) => return Err(unread(form, "its first bytes are a signature too")),
        Err(e) => return Err(unread(form, e)),
    }
    let close = |a: i32, b: i32| a.saturating_add(1) >= b;
    let bones = read
        .tracks
        .iter()
        .filter(|t| {
            t.rotations
                .windows(2)
                .any(|k| close(k[0].frame, k[1].frame))
                || t.translations
                    .windows(2)
                    .any(|k| close(k[0].frame, k[1].frame))
        })
        .count();
    let notes = match bones {
        0 => Vec::new(),
        n => vec![format!(
            "{n} of {} bones have keys one frame apart: the client can pick another key there, so the motion can look \
             different. Every key is kept.",
            read.tracks.len()
        )],
    };
    Ok(Respelled {
        bytes: out,
        lost: Vec::new(),
        filled: Vec::new(),
        notes,
    })
}

/// An effect with the signature `to`: `EFT`, `EF2` or `EF3`. An EF3 record has two words more: the first not 0, a mesh
/// hides what is behind it; the second 1, the record is drawn on the ground.
pub fn eft(bytes: &[u8], to: &str) -> Result<Respelled> {
    if !matches!(to, "EFT" | "EF2" | "EF3") {
        return Err(refuse("An effect's signature is EFT, EF2 or EF3"));
    }
    let (file, spots) = effect::eft_spots(bytes)?;
    if file.signature == to.as_bytes() {
        return Err(already(to));
    }
    let words = |form: &[u8]| if form == b"EF3" { 8 } else { 0 };
    let (cut, fill) = (words(&file.signature), words(to.as_bytes()));
    let out = splice(bytes, to.as_bytes(), 3, &spots, cut, fill);
    effect::eft(&out).map_err(|e| unread(to, e))?;
    let lost = ["a mesh hides what is behind it", "1: drawn on the ground"]
        .iter()
        .enumerate()
        .filter_map(|(word, use_of)| {
            let rows: Vec<String> = (file.records.iter().enumerate())
                .filter(|(_, r)| r.ef3_render_fields[word] != 0)
                .map(|(n, _)| n.to_string())
                .collect();
            let what = format!("{} EF3 word ({use_of})", ["First", "Second"][word]);
            line(&what, "record", rows.len(), rows)
        })
        .collect();
    let added = if fill > 0 { spots.len() } else { 0 };
    Ok(Respelled {
        bytes: out,
        lost,
        filled: line("Both EF3 words, as 0", "record", added, Vec::new())
            .into_iter()
            .collect(),
        notes: if cut == fill {
            vec!["The client reads EFT and EF2 alike: only the name at the start changes.".into()]
        } else {
            Vec::new()
        },
    })
}

/// A `.Seff` of format `to`, 5 or 7: the formats the four clients have. Format 7 has a last word in each emitter, which
/// the client reads and never uses. A file whose records are not slots 0, 1, 2, ... is refused: the client skips such a
/// record by its id alone and reads on in its body, so where the emitters lie is not known.
pub fn seff(bytes: &[u8], to: u32) -> Result<Respelled> {
    if !matches!(to, 5 | 7) {
        return Err(refuse("A .Seff is changed to format 5 or 7"));
    }
    let form = format!("format {to}");
    let (file, spots) = effect::seff_spots(bytes)?;
    if file.format == to {
        return Err(already(&form));
    }
    if !matches!(file.format, 5 | 7) {
        return Err(refuse(format!(
            "This .Seff is format {}: only formats 5 and 7 change into each other",
            file.format
        )));
    }
    let expected = file.record_count.clamp(0, SEFF_SLOT_COUNT as i32) as usize;
    let in_order = (file.groups.iter().enumerate()).all(|(n, g)| g.slot as usize == n);
    if !in_order || file.groups.len() != expected {
        return Err(refuse(
            "This .Seff has a record whose number is not its place in the file. The client skips it unread, so its \
             format cannot be changed safely",
        ));
    }
    let (cut, fill) = if to == 5 { (4, 0) } else { (0, 4) };
    let out = splice(bytes, &to.to_le_bytes(), 4, &spots, cut, fill);
    effect::seff(&out).map_err(|e| unread(&form, e))?;
    let rows: Vec<String> = (file.groups.iter())
        .flat_map(|g| (g.emitters.iter().enumerate()).map(move |(n, e)| (g.slot, n, e.trailing)))
        .filter(|(.., trailing)| *trailing != 0)
        .map(|(slot, n, _)| format!("{slot}:{n}"))
        .collect();
    let added = if fill > 0 { spots.len() } else { 0 };
    Ok(Respelled {
        bytes: out,
        lost: line(
            "Last word (the client does not use it)",
            "emitter",
            rows.len(),
            rows,
        )
        .into_iter()
        .collect(),
        filled: line("Last word, as 0", "emitter", added, Vec::new())
            .into_iter()
            .collect(),
        notes: Vec::new(),
    })
}

#[cfg(test)]
#[path = "respell_real_tests.rs"]
mod real_tests;
#[cfg(test)]
#[path = "respell_tests.rs"]
mod tests;
