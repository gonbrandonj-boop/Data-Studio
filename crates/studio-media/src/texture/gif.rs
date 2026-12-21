//! The first frame of a GIF (87a or 89a), to look at: nothing here writes one. Of an animation the rest is only noticed,
//! so that the picture's kind says it.

use super::import::{Image, Stored};
use super::ktx2::{TexFormat, check_size};
use crate::error::{FormatError, Result};

/// LZW codes have 12 bits at most.
const CODES: usize = 4096;

fn bad(what: &str) -> FormatError {
    FormatError::invalid(format!("GIF: {what}"))
}

struct Reader<'a>(&'a [u8]);

impl<'a> Reader<'a> {
    fn take(&mut self, n: usize) -> Result<&'a [u8]> {
        let (taken, rest) = (self.0.split_at_checked(n)).ok_or_else(|| bad("the file is cut"))?;
        self.0 = rest;
        Ok(taken)
    }

    fn byte(&mut self) -> Result<u8> {
        Ok(self.take(1)?[0])
    }

    fn word(&mut self) -> Result<usize> {
        let b = self.take(2)?;
        Ok(usize::from(u16::from_le_bytes([b[0], b[1]])))
    }

    /// The colour table `flags` tells of, if any.
    fn colours(&mut self, flags: u8) -> Result<Option<&'a [u8]>> {
        (flags & 0x80 != 0)
            .then(|| self.take(3 << ((flags & 7) + 1)))
            .transpose()
    }

    /// The data of a run of sub-blocks, joined.
    fn blocks(&mut self) -> Result<Vec<u8>> {
        let mut out = Vec::new();
        loop {
            match self.byte()? {
                0 => return Ok(out),
                n => out.extend_from_slice(self.take(usize::from(n))?),
            }
        }
    }

    /// Passes a frame whose start ([`Self::next_frame`]) was just read: its place and size, its own colours and its
    /// packed pixels.
    fn skip_frame(&mut self) -> Result<()> {
        self.take(8)?;
        let flags = self.byte()?;
        self.colours(flags)?;
        self.byte()?;
        self.skip_blocks()
    }

    /// Passes a run of sub-blocks without keeping it.
    fn skip_blocks(&mut self) -> Result<()> {
        loop {
            match self.byte()? {
                0 => return Ok(()),
                n => drop(self.take(usize::from(n))?),
            }
        }
    }

    /// Goes to the next frame: whether there is one, and the transparent colour told of on the way.
    fn next_frame(&mut self) -> Result<(bool, Option<u8>)> {
        let mut clear = None;
        loop {
            match self.byte()? {
                b',' => return Ok((true, clear)),
                b';' => return Ok((false, clear)),
                b'!' => {
                    let control = self.byte()? == 0xF9;
                    let data = self.blocks()?;
                    if let (true, [flags, _, _, index, ..]) = (control, &data[..]) {
                        clear = (flags & 1 != 0).then_some(*index);
                    }
                }
                _ => return Err(bad("a block is of no known kind")),
            }
        }
    }
}

/// Reads the first frame of `bytes` on its logical screen, transparent around it.
pub fn read(bytes: &[u8]) -> Result<Image> {
    let mut file = Reader(bytes);
    if !matches!(file.take(6)?, b"GIF87a" | b"GIF89a") {
        return Err(bad("it does not start as one"));
    }
    let (width, height) = (file.word()?, file.word()?);
    check_size(TexFormat::Rgba8, width as u32, height as u32)?;
    let flags = file.take(3)?[0];
    let global = file.colours(flags)?;
    let (true, clear) = file.next_frame()? else {
        return Err(bad("it holds no picture"));
    };
    let (left, top) = (file.word()?, file.word()?);
    let (w, h) = (file.word()?, file.word()?);
    if w == 0 || h == 0 || left + w > width || top + h > height {
        return Err(bad("its frame does not fit its size"));
    }
    let flags = file.byte()?;
    let colours = (file.colours(flags)?.or(global)).ok_or_else(|| bad("it has no colours"))?;
    let bits = file.byte()?;
    let pixels = unpack(&file.blocks()?, bits, w * h)?;

    let rows: Vec<usize> = if flags & 0x40 != 0 {
        let passes = [(0, 8), (4, 8), (2, 4), (1, 2)];
        (passes.into_iter())
            .flat_map(|(first, step)| (first..h).step_by(step))
            .collect()
    } else {
        (0..h).collect()
    };
    let mut rgba = vec![0; width * height * 4];
    for (row, y) in pixels.chunks_exact(w).zip(rows) {
        let at = ((top + y) * width + left) * 4;
        for (out, &index) in rgba[at..at + w * 4]
            .as_chunks_mut::<4>()
            .0
            .iter_mut()
            .zip(row)
        {
            if Some(index) == clear {
                continue;
            }
            let at = usize::from(index) * 3;
            let colour = (colours.get(at..at + 3)).ok_or_else(|| bad("a colour is missing"))?;
            *out = [colour[0], colour[1], colour[2], 255];
        }
    }
    // The first frame is whole: what is wrong after it changes nothing shown, and ends the count.
    let (mut frames, mut cut) = (1usize, false);
    loop {
        match file.next_frame() {
            Ok((true, _)) if file.skip_frame().is_ok() => frames += 1,
            Ok((false, _)) => break,
            _ => {
                cut = true;
                break;
            }
        }
    }
    let palette = format!("{} colours", colours.len() / 3);
    let kind = match (frames, cut) {
        (1, false) => format!("GIF, {palette}"),
        (1, true) => format!("GIF, {palette}, cut after its first frame"),
        (n, false) => format!("GIF animation of {n} frames, only the first shown, {palette}"),
        (n, true) => {
            format!(
                "GIF animation of at least {n} frames (cut after them), only the first shown, {palette}"
            )
        }
    };
    Ok(Image {
        width: width as u32,
        height: height as u32,
        stored: Stored::Rgba(vec![rgba]),
        kind,
    })
}

/// The `count` colour indices LZW packed in `data`, whose colours have `bits` bits.
fn unpack(data: &[u8], bits: u8, count: usize) -> Result<Vec<u8>> {
    if !(2..=8).contains(&bits) {
        return Err(bad("its colours have a wrong number of bits"));
    }
    let clear = 1usize << bits;
    // Of each code: the one it goes on from, its last colour, its first colour and its length.
    let mut before = [0u16; CODES];
    let mut last: [u8; CODES] = std::array::from_fn(|n| n as u8);
    let mut first = last;
    let mut length = [1u16; CODES];
    let (mut next, mut size, mut previous) = (clear + 2, bits + 1, None);
    let (mut held, mut have) = (0u32, 0u8);
    let mut data = data.iter();
    let mut out: Vec<u8> = Vec::new();
    while out.len() < count {
        while have < size {
            let byte = data.next().ok_or_else(|| bad("its picture is cut"))?;
            held |= u32::from(*byte) << have;
            have += 8;
        }
        let code = held as usize & ((1 << size) - 1);
        held >>= size;
        have -= size;
        if code == clear {
            (next, size, previous) = (clear + 2, bits + 1, None);
            continue;
        }
        if code == clear + 1 {
            return Err(bad("its picture is cut"));
        }
        match previous {
            Some(p) if code <= next => {
                // The table full, its codes are used as they are until it is cleared.
                if next < CODES {
                    before[next] = p as u16;
                    last[next] = first[if code == next { p } else { code }];
                    first[next] = first[p];
                    length[next] = length[p] + 1;
                    next += 1;
                    if next == 1 << size && size < 12 {
                        size += 1;
                    }
                }
            }
            None if code < clear => {}
            _ => return Err(bad("its picture is damaged")),
        }
        previous = Some(code);
        let start = out.len();
        out.resize(start + usize::from(length[code]), 0);
        let mut from = code;
        for pixel in out[start..].iter_mut().rev() {
            *pixel = last[from];
            from = usize::from(before[from]);
        }
    }
    out.truncate(count);
    Ok(out)
}

#[cfg(test)]
mod tests {
    #![allow(clippy::unwrap_used)]

    use super::*;

    const COLOURS: [[u8; 3]; 4] = [[255, 0, 0], [0, 255, 0], [0, 0, 255], [9, 8, 7]];

    /// `pixels` as LZW of 2-bit colours whose codes stay 3 bits wide: cleared after every second one.
    fn pack(pixels: &[u8]) -> Vec<u8> {
        let codes = pixels
            .chunks(2)
            .flat_map(|p| std::iter::once(4).chain(p.iter().copied()));
        pack_codes(&codes.chain([5]).collect::<Vec<_>>())
    }

    fn pack_codes(codes: &[u8]) -> Vec<u8> {
        let bits: Vec<u8> = (codes.iter())
            .flat_map(|c| (0..3).map(move |n| c >> n & 1))
            .collect();
        let byte = |b: &[u8]| b.iter().rev().fold(0, |v, bit| v << 1 | bit);
        bits.chunks(8).map(byte).collect()
    }

    /// A frame at 1, 1 with the picture flags `flags`, its own colours when given, its data in sub-blocks of 3 bytes.
    fn frame(w: u8, h: u8, flags: u8, colours: &[[u8; 3]], data: &[u8]) -> Vec<u8> {
        let mut out = vec![b',', 1, 0, 1, 0, w, 0, h, 0, flags];
        out.extend(colours.as_flattened());
        out.push(2);
        for block in data.chunks(3) {
            out.push(block.len() as u8);
            out.extend(block);
        }
        out.push(0);
        out
    }

    /// A GIF of `w` x `h` with [`COLOURS`] for all frames.
    fn gif(w: u16, h: u16, blocks: &[&[u8]]) -> Vec<u8> {
        let mut out = b"GIF89a".to_vec();
        out.extend([w.to_le_bytes(), h.to_le_bytes()].as_flattened());
        out.extend([0x81, 0, 0]);
        out.extend(COLOURS.as_flattened());
        out.extend(blocks.concat());
        out
    }

    fn rgba(image: &Image) -> &[[u8; 4]] {
        let Stored::Rgba(levels) = &image.stored else {
            panic!("a GIF holds pixels")
        };
        levels[0].as_chunks::<4>().0
    }

    /// 2x5 pixels interlaced at 1, 1 of a 4x7 screen, colour 3 transparent: rows 0, 4, 2, 1, 3 are stored in that order.
    fn interlaced() -> Vec<u8> {
        let control = [b'!', 0xF9, 4, 1, 0, 0, 3, 0];
        let comment = [b'!', 0xFE, 2, b'h', b'i', 0];
        let stored = pack(&[0, 0, 1, 1, 2, 2, 0, 3, 3, 1]);
        gif(
            4,
            7,
            &[&comment, &control, &frame(2, 5, 0x40, &[], &stored), b";"],
        )
    }

    #[test]
    fn an_interlaced_frame_with_transparency_is_put_in_its_place() {
        let image = read(&interlaced()).unwrap();
        assert_eq!(
            (image.width, image.height, &*image.kind),
            (4, 7, "GIF, 4 colours")
        );
        let pixels = rgba(&image);
        let want = [[0, 0], [0, 3], [2, 2], [3, 1], [1, 1]];
        for (n, got) in pixels.iter().enumerate() {
            let (x, y) = (n % 4, n / 4);
            let index = ((1..3).contains(&x) && (1..6).contains(&y)).then(|| want[y - 1][x - 1]);
            let shown = match index {
                None | Some(3) => [0; 4],
                Some(i) => [COLOURS[i][0], COLOURS[i][1], COLOURS[i][2], 255],
            };
            assert_eq!(*got, shown, "{x}, {y}");
        }
    }

    /// A frame's own colours go before the file's, codes grow past 3 bits, and a second frame is told of.
    #[test]
    fn a_frame_s_own_colours_and_a_second_frame_are_seen() {
        // clear, 1, then 6 (not in the table yet: 1 1), 7 (1 1 1): six pixels in three codes.
        let own = [[1, 1, 1], [2, 3, 4]];
        let run = pack_codes(&[4, 1, 6, 7]);
        let one = frame(3, 2, 0x80, &own, &run);
        let bytes = gif(4, 3, &[&one, &one, b";"]);
        let image = read(&bytes).unwrap();
        assert_eq!(
            image.kind,
            "GIF animation of 2 frames, only the first shown, 2 colours"
        );
        // Three frames, the file cut inside the third: the two whole ones are counted, and the cut is said.
        let three = gif(4, 3, &[&one, &one, &one, b";"]);
        let cut = read(&three[..three.len() - 4]).unwrap();
        assert_eq!(
            cut.kind,
            "GIF animation of at least 2 frames (cut after them), only the first shown, 2 colours"
        );
        assert_eq!(rgba(&cut), rgba(&image));
        let whole = read(&three).unwrap();
        assert!(
            whole.kind.starts_with("GIF animation of 3 frames"),
            "{}",
            whole.kind
        );
        let shown = rgba(&image)
            .iter()
            .filter(|p| **p == [2, 3, 4, 255])
            .count();
        assert_eq!(shown, 6);
        let old = [b"GIF87a", &bytes[6..]].concat();
        assert_eq!(read(&old).unwrap().kind, image.kind);
    }

    /// Every code is a plain colour and the table is never cleared: codes widen as it fills, then keep 12 bits.
    #[test]
    fn codes_grow_to_12_bits_and_stay() {
        let pixels: Vec<u8> = (0..6000u32).map(|n| (n * 7 % 251) as u8).collect();
        let (mut bits, mut size, mut next) = (Vec::new(), 9, 258u32);
        for (n, &p) in pixels.iter().enumerate() {
            bits.extend((0..size).map(|b| p.checked_shr(b).unwrap_or(0) & 1));
            if n > 0 && next < 4096 {
                next += 1;
                if next == 1 << size && size < 12 {
                    size += 1;
                }
            }
        }
        let byte = |b: &[u8]| b.iter().rev().fold(0, |v, bit| v << 1 | bit);
        let data: Vec<u8> = bits.chunks(8).map(byte).collect();
        assert_eq!(size, 12);
        assert_eq!(unpack(&data, 8, pixels.len()).unwrap(), pixels);
    }

    #[test]
    fn cut_changed_and_huge_files_are_refused_and_never_crash() {
        let whole = interlaced();
        // All but the end mark and the data's end are needed.
        for end in 0..whole.len() - 1 {
            assert!(read(&whole[..end]).is_err(), "{end}");
        }
        for at in 0..whole.len() {
            for value in 0..=255 {
                let mut changed = whole.clone();
                changed[at] = value;
                // A changed size would fill memory for nothing here; it is bounded below.
                if !(6..10).contains(&at) {
                    let _ = read(&changed);
                }
            }
        }
        let data = pack(&[0, 1]);
        for (w, h, frame, words) in [
            (0, 4, frame(2, 1, 0, &[], &data), "budget"),
            (65535, 65535, frame(2, 1, 0, &[], &data), "budget"),
            (2, 2, frame(2, 1, 0, &[], &data), "does not fit"),
            (9, 9, frame(2, 2, 0, &[], &data), "cut"),
            (9, 9, frame(2, 1, 0, &[], &pack_codes(&[4, 7])), "damaged"),
            (
                9,
                9,
                frame(2, 1, 0x80, &[[0; 3]; 2], &pack(&[0, 2])),
                "colour",
            ),
            (9, 9, b";".to_vec(), "no picture"),
        ] {
            let refused = read(&gif(w, h, &[&frame])).unwrap_err().to_string();
            assert!(refused.contains(words), "{refused}");
        }
    }
}
