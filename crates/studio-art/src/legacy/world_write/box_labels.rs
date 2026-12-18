//! Label files: `world\<map>.txt` and its language copies `world\<map>_<language>.txt` beside the `.wld`. Each is
//! UTF-16 text (the FF FE mark first), one line per label: the named box's row, a TAB, the name shown. The row counts
//! every named box of the map, so taking a box out moves the rows after it: [`relabel`] points each line at its box's
//! new row and drops the lines of a box taken out (no box would hold them; kept, they would rename the box that slid
//! into the row).

use crate::error::Result;

use super::refuse;

/// Whether `path` is a label file of the map `wld` (both client paths, `\` or `/`, any case): the same folder, and
/// `<map>.txt` or `<map>_<anything>.txt`.
pub fn is_label_of(wld: &str, path: &str) -> bool {
    let split = |p: &str| {
        let p = p.replace('\\', "/").to_ascii_lowercase();
        match p.rsplit_once('/') {
            Some((dir, file)) => (dir.to_owned(), file.to_owned()),
            None => (String::new(), p),
        }
    };
    let ((wdir, wfile), (dir, file)) = (split(wld), split(path));
    let (Some(map), Some(stem)) = (wfile.strip_suffix(".wld"), file.strip_suffix(".txt")) else {
        return false;
    };
    !map.is_empty()
        && dir == wdir
        && (stem == map || stem.strip_prefix(map).is_some_and(|r| r.starts_with('_')))
}

/// A line's leading white space and the row it names; `None` for a blank line. A line that names no row the studio can
/// read is refused: re-pointed rows would leave it naming another box.
fn row_of(line: &[u16]) -> Result<Option<(usize, usize, usize)>> {
    let space = |u: &u16| matches!(*u, 0x20 | 0x09 | 0x0D | 0x0A);
    let lead = line.iter().take_while(|u| space(u)).count();
    let digits = line[lead..]
        .iter()
        .take_while(|&&u| (0x30..=0x39).contains(&u))
        .count();
    if digits == 0 {
        return if lead == line.len() {
            Ok(None)
        } else {
            Err(refuse("a line does not start with a named box's row"))
        };
    }
    let text: String = line[lead..lead + digits]
        .iter()
        .map(|&u| char::from(u as u8))
        .collect();
    let row = text
        .parse::<usize>()
        .map_err(|_| refuse("a line names a row too large to read"))?;
    Ok(Some((lead, digits, row)))
}

/// The label file `bytes` with every line re-pointed by `moved` (a named box's row before, its row now or `None` when
/// taken out); a line naming a row past `moved` is kept as it is. `None` when nothing changes. Refused, in words, when
/// the file is not UTF-16 text with its mark or a line names no row.
pub fn relabel(bytes: &[u8], moved: &[Option<usize>]) -> Result<Option<Vec<u8>>> {
    if !bytes.starts_with(&[0xFF, 0xFE]) || !bytes.len().is_multiple_of(2) {
        return Err(refuse("it is not UTF-16 text with its FF FE mark"));
    }
    let units: Vec<u16> = bytes[2..]
        .as_chunks::<2>()
        .0
        .iter()
        .map(|c| u16::from_le_bytes(*c))
        .collect();
    let mut out: Vec<u16> = Vec::with_capacity(units.len());
    let mut changed = false;
    for (n, line) in units.split_inclusive(|&u| u == 0x0A).enumerate() {
        let read = row_of(line).map_err(|e| refuse(format!("line {}: {e}", n + 1)))?;
        match read.and_then(|(lead, digits, row)| moved.get(row).map(|m| (lead, digits, row, *m))) {
            Some((_, _, _, None)) => changed = true,
            Some((lead, digits, row, Some(now))) if now != row => {
                out.extend(&line[..lead]);
                out.extend(now.to_string().bytes().map(u16::from));
                out.extend(&line[lead + digits..]);
                changed = true;
            }
            _ => out.extend(line),
        }
    }
    Ok(changed.then(|| {
        let mut b = vec![0xFF, 0xFE];
        b.extend(out.iter().flat_map(|u| u.to_le_bytes()));
        b
    }))
}

/// Where each named box of a map with `count` of them lies after `ops` in order (`Some(true)`: one added after the last,
/// `Some(false)`: row `k` taken out); `None` for a box taken out.
pub fn moved_rows(
    count: usize,
    ops: impl IntoIterator<Item = (bool, usize)>,
) -> Vec<Option<usize>> {
    // Each row now, by the row it had before (`None`: a box added since).
    let mut now: Vec<Option<usize>> = (0..count).map(Some).collect();
    for (added, row) in ops {
        if added {
            now.push(None);
        } else if row < now.len() {
            now.remove(row);
        }
    }
    let mut moved = vec![None; count];
    for (at, was) in now.iter().enumerate() {
        if let Some(was) = was {
            moved[*was] = Some(at);
        }
    }
    moved
}
