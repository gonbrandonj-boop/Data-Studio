//! A recipe's checks: that its layout is one a reader and a writer agree on, its numbers bounded, before it runs.

use studio_crypt::block::key_lengths;

use super::*;

/// The most bytes constant additional data holds.
const MAX_AAD_HEX: usize = 1024;
/// The longest nonce GCM and EAX take.
const MAX_NONCE: usize = 256;

impl Recipe {
    /// Whether a key of `len` bytes keys its cipher.
    pub(super) fn key_ok(&self, len: usize) -> bool {
        if let Some(s) = &self.stream {
            return super::super::engine::stream_key_ok(s, len);
        }
        let lens = key_lengths(&self.cipher);
        match self.mode {
            Mode::Xts | Mode::Siv => len.is_multiple_of(2) && lens.contains(&(len / 2)),
            Mode::GcmSiv => self.cipher.cipher == CipherId::Aes && matches!(len, 16 | 32),
            _ => lens.contains(&len),
        }
    }

    /// Why a stated recipe cannot be used, if it cannot.
    pub fn check(&self) -> std::result::Result<(), String> {
        let pos_ok = |p: Pos| p.at <= MAX_OFFSET;
        if self.header > MAX_OFFSET || self.trailer > MAX_OFFSET {
            return Err(format!("a header or trailer is at most {MAX_OFFSET} bytes"));
        }
        self.cipher_ok()?;
        let (len, salt) = match &self.kdf {
            Kdf::Raw => (None, None),
            Kdf::Sha256 { len } => (Some(*len), None),
            Kdf::Hkdf {
                salt,
                info,
                len,
                info_by,
            } => {
                if info.len() > 256 {
                    return Err("the HKDF info is at most 256 characters".into());
                }
                if let Some(by) = info_by {
                    by_ok(by, info, self.header)?;
                }
                (Some(*len), *salt)
            }
            Kdf::Pbkdf2 {
                salt,
                iterations,
                len,
                prf,
            } => {
                if !(1..=MAX_ROUNDS).contains(iterations) {
                    return Err(format!("PBKDF2 takes 1 to {MAX_ROUNDS} rounds"));
                }
                if *prf == kdf::Hash::Md5 {
                    return Err("PBKDF2 takes HMAC-SHA1, -SHA256 or -SHA512".into());
                }
                // Refused here, before running, rather than by studio-crypt's limit as an empty key.
                if self.kdf_work() > kdf::LIMITS.max_iterations {
                    return Err(format!(
                        "PBKDF2 of {iterations} rounds for {len} bytes is more work than a layout may take"
                    ));
                }
                (Some(*len), *salt)
            }
            Kdf::Digest { hash, len } => {
                if kdf::Hash::size(*hash) < *len {
                    return Err("a digest is shorter than the key it is to give".into());
                }
                (Some(*len), None)
            }
            Kdf::Evp { salt, len, .. } => (Some(*len), *salt),
        };
        if let Some(n) = len
            && (n > MAX_KEY || !self.key_ok(n))
        {
            return Err(
                match self.stream.is_none()
                    && is_aes(&self.cipher)
                    && !matches!(self.mode, Mode::Xts | Mode::Siv)
                {
                    true => "a derived key is 16, 24 or 32 bytes".into(),
                    false => format!("a derived key of {n} bytes does not key this cipher"),
                },
            );
        }
        if salt.is_some_and(|s| s.len == 0 || s.len > 256 || !pos_ok(s.pos)) {
            return Err("a salt is 1 to 256 bytes, within the first 64 KiB".into());
        }
        if let Iv::At { pos } = self.iv
            && !pos_ok(pos)
        {
            return Err("the IV or nonce is within the first or last 64 KiB".into());
        }
        if self.iv.from_key() && self.iv_len() > super::MAX_KEY_IV {
            return Err(format!(
                "an IV of more than {} bytes is not made from the key; it is in the file",
                super::MAX_KEY_IV
            ));
        }
        // An MD5 is 16 bytes: it makes no longer IV.
        if self.iv == Iv::KeyMd5 && self.iv_len() > BLOCK {
            return Err("an IV made by MD5 of the key is 16 bytes; this cipher's is longer".into());
        }
        if let Some(s) = self.size
            && (!s.int().ok() || !pos_ok(s.pos))
        {
            return Err(
                "a size field is 1, 2, 4 or 8 bytes, within the first or last 64 KiB".into(),
            );
        }
        self.nonce_ok()?;
        self.tag_ok()?;
        if let Some(t) = self.text {
            t.check()?;
        }
        if let Some(m) = self.mac
            && ![m.at, m.from, m.to].into_iter().all(|p| p.at <= MAX_OFFSET)
        {
            return Err("an HMAC and what it covers are within the first or last 64 KiB".into());
        }
        if self.fresh_salt && self.iv.from_key() {
            return Err("an IV derived from the key cannot have a new salt each save".into());
        }
        if self.aad_zero_size && (!self.aad_header || self.size.is_none()) {
            return Err("only an authenticated header with a size field can have it zeroed".into());
        }
        if let Some(c) = self.chunk {
            self.chunk_ok(c)?;
        }
        Ok(())
    }

    /// An HMAC lies in the header or the trailer (where a save writes it, after all else, over no other field) and covers
    /// all of the encrypted data: only then does it say the whole file is right.
    /// Whether its HMAC covers all of the encrypted data: from within the header to within the trailer. Only then does
    /// it say the whole file is right.
    pub(crate) fn mac_covers_all(&self) -> bool {
        self.mac.is_some_and(|m| {
            !m.from.from_end && m.from.at <= self.header && m.to.from_end && m.to.at <= self.trailer
        })
    }

    /// Why it cannot be written back, if it cannot: its HMAC lies where a save, writing it last, would change another
    /// field or the bytes it covers. It still opens, read only.
    pub(crate) fn write_reason(&self) -> Option<String> {
        let m = self.mac?;
        self.mac_ok(m)
            .err()
            .map(|why| format!("{why}, so a save could not write it: it opens read only"))
    }

    fn mac_ok(&self, m: super::super::mac::MacField) -> std::result::Result<(), String> {
        const LEN: usize = super::super::mac::LEN;
        self.field_ok(m.at, LEN, "its HMAC")?;
        if !self.mac_covers_all() {
            return Err("its HMAC covers less than all of the encrypted data".into());
        }
        let apart = match m.at.from_end {
            false => m.from.at >= m.at.at + LEN,
            true => m.to.at >= m.at.at,
        };
        if !apart {
            return Err("its HMAC covers itself".into());
        }
        Ok(())
    }

    /// Why a key check of `len` bytes at `at` could not be written after this layer, if it could not: it lies outside
    /// the header and trailer (in the data), over a field, in bytes a tag or HMAC covers, or the layer is text.
    pub(crate) fn fingerprint_reason(&self, at: Pos, len: usize) -> Option<String> {
        if self.text.is_some() {
            return Some("its key check lies in text the outer layer encodes".into());
        }
        if let Err(why) = self.field_ok(at, len, "its key check") {
            return Some(why);
        }
        let m = self.mac?;
        let mac = (m.at, super::super::mac::LEN);
        let covered = match at.from_end {
            false => !m.from.from_end && m.from.at < at.at.saturating_add(len),
            true => m.to.from_end && m.to.at < at.at,
        };
        (covered || overlaps(mac, (at, len)))
            .then(|| "its key check lies in bytes its HMAC covers or holds".into())
    }

    /// Whether `len` bytes at `at`, written after the rest, lie in the header or trailer clear of every field: the
    /// IV, tag, size, salt, chunk fields and additional data (written last, they would change them).
    fn field_ok(&self, at: Pos, len: usize, what: &str) -> std::result::Result<(), String> {
        let in_header = !at.from_end && at.at.saturating_add(len) <= self.header;
        let in_trailer = at.from_end && at.at >= len && at.at <= self.trailer;
        if !in_header && !in_trailer {
            return Err(format!("{what} lies outside the header and the trailer"));
        }
        if in_header && self.aad_header {
            return Err(format!(
                "{what} lies in a header a tag covers (a tag is written before it)"
            ));
        }
        if self
            .fields(at, len)
            .into_iter()
            .any(|f| overlaps(f, (at, len)))
        {
            return Err(format!(
                "{what} lies over its IV, tag, size, salt, chunk or additional-data field"
            ));
        }
        Ok(())
    }

    /// The fields the layer writes in its header and trailer; additional data reaching from one end to the other
    /// counted as over `at`.
    fn fields(&self, at: Pos, len: usize) -> Vec<(Pos, usize)> {
        let mut fields: Vec<(Pos, usize)> = Vec::new();
        if let Iv::At { pos } = self.iv {
            fields.push((pos, self.iv_len()));
        }
        if self.aead()
            && let Some(p) = self.tag_at()
        {
            fields.push((p, self.tag_len()));
        }
        fields.extend(self.size.map(|f| (f.pos, f.width)));
        fields.extend(self.kdf.salt().map(|s| (s.pos, s.len)));
        if let Kdf::Hkdf {
            info_by: Some(by), ..
        } = &self.kdf
        {
            fields.push((Pos::start(by.at), 1));
        }
        if let Some(c) = self.chunk {
            fields.extend(c.size_at.map(|s| (s.pos, s.width)));
            // A table's count, then as many entries as the header holds.
            fields.extend(c.table.map(|t| (t.pos, self.header.max(t.count.width))));
        }
        for r in self.aad.iter().flat_map(|a| &a.ranges) {
            if r.from.from_end == r.to.from_end {
                let (lo, hi) = match r.from.from_end {
                    false => (r.from.at, r.to.at),
                    true => (r.to.at, r.from.at),
                };
                let start = if r.from.from_end { hi } else { lo };
                fields.push((
                    Pos {
                        at: start,
                        from_end: r.from.from_end,
                    },
                    hi.saturating_sub(lo),
                ));
            } else {
                fields.push((at, len));
            }
        }
        fields
    }

    /// The cipher and the mode's own settings.
    pub(super) fn cipher_ok(&self) -> std::result::Result<(), String> {
        self.cipher
            .check()
            .map_err(|e| format!("its cipher: {e}"))?;
        match (&self.stream, self.mode) {
            (Some(_), Mode::Stream) if is_aes(&self.cipher) => {}
            (Some(_), Mode::Stream) => return Err("a stream cipher names no block cipher".into()),
            (None, Mode::Stream) => return Err("a stream mode names its stream cipher".into()),
            (Some(_), _) => return Err("a stream cipher takes the stream mode".into()),
            (None, _) => {}
        }
        if let Some(StreamSpec::Rc4 { drop }) = self.stream
            && drop > studio_crypt::stream::RC4_MAX_SKIP
        {
            return Err(format!(
                "RC4 drops at most {} bytes (64 MiB), far past any client's",
                studio_crypt::stream::RC4_MAX_SKIP
            ));
        }
        let bs = self.bs();
        if self.mode.needs_128() && bs != BLOCK {
            return Err(format!("{} needs a 128-bit block cipher", self.mode.name()));
        }
        if self.mode == Mode::GcmSiv && self.cipher.cipher != CipherId::Aes {
            return Err("GCM-SIV is AES's".into());
        }
        if self.tail.is_some()
            && (!matches!(self.mode, Mode::Ecb | Mode::Cbc)
                || self.padded
                || self.padding.is_some_and(|p| p != Padding::None)
                || self.chunk.is_some())
        {
            return Err("a kept short last block is for ECB or CBC unpadded, not in chunks".into());
        }
        if self.padding.is_some() && !self.mode.whole_blocks() {
            return Err("only ECB, CBC, PCBC and IGE are padded".into());
        }
        match self.segment {
            Some(s) if self.mode != Mode::Cfb || s == 0 || s > bs => {
                return Err("a CFB segment is 1 byte to a block, for CFB".into());
            }
            _ => {}
        }
        if let Some(c) = self.counter
            && (self.mode != Mode::Ctr || c.width == 0 || c.offset.saturating_add(c.width) > bs)
        {
            return Err("a counter field lies within CTR's counter block".into());
        }
        if self.unit_from_offset.is_some_and(|d| d == 0)
            || (self.unit_from_offset.is_some() && self.xts.is_none())
        {
            return Err("a first unit from the entry's offset is for XTS with sectors, divided by 1 or more".into());
        }
        if let Some(s) = self.counter_start {
            let c = match (self.counter, self.nonce_len) {
                (Some(c), _) => c,
                (None, Some(n)) if n < bs => Counter {
                    offset: n,
                    width: bs - n,
                    big_endian: true,
                },
                (None, _) => Counter::full_be(bs),
            };
            if self.mode != Mode::Ctr || !s.apply(c, &mut vec![0; bs]) {
                return Err(
                    "a counter's start value is for CTR, and fits its counter field".into(),
                );
            }
        }
        match (self.mode, self.xts) {
            (Mode::Xts, Some(x)) if !(BLOCK..=MAX_CHUNK).contains(&x.sector) => {
                Err(format!("an XTS sector is {BLOCK} to {MAX_CHUNK} bytes"))
            }
            (Mode::Xts, _) | (_, None) => Ok(()),
            (_, Some(_)) => Err("only XTS has sectors".into()),
        }
    }

    pub(super) fn nonce_ok(&self) -> std::result::Result<(), String> {
        let Some(n) = self.nonce_len else {
            return Ok(());
        };
        let range = match self.mode {
            Mode::Ctr => 1..=self.bs(),
            // GCM hashes a nonce of any length but 12 into its first counter block (GHASH); EAX takes any length.
            Mode::Gcm | Mode::Eax => 1..=MAX_NONCE,
            Mode::Ccm => 7..=13,
            Mode::Ocb => 1..=15,
            Mode::Siv => 1..=32,
            // Its nonce's one length, stated: accepted as it is.
            Mode::GcmSiv => NONCE..=NONCE,
            Mode::Stream if self.stream.is_some() => {
                let n = self.stream.as_ref().map_or(0, |s| s.nonce_len());
                n..=n
            }
            _ => {
                return Err(format!("{} takes no nonce length", self.mode.name()));
            }
        };
        if !range.contains(&n) {
            return Err(format!(
                "{} takes no nonce of its own length {n}",
                self.mode.name()
            ));
        }
        Ok(())
    }

    /// The tag's length and place.
    pub(super) fn tag_ok(&self) -> std::result::Result<(), String> {
        let pos_ok = |p: Pos| p.at <= MAX_OFFSET;
        let aead = self.aead();
        if let Some(t) = self.tag_len {
            // A stream AEAD's Poly1305 tag may be cut ([`studio_crypt::stream::open_truncated`]).
            let fixed16 = matches!(self.mode, Mode::Siv | Mode::GcmSiv);
            let ok = aead
                && (4..=16).contains(&t)
                && (!fixed16 || t == 16)
                && (self.mode != Mode::Ccm || t.is_multiple_of(2));
            if !ok {
                return Err(
                    "a tag is 4 to 16 bytes, for a tagged mode (CCM's even; SIV's and GCM-SIV's 16)"
                        .into(),
                );
            }
        }
        if let Some(a) = &self.aad {
            if !aead || self.aad_header {
                return Err(
                    "additional data ranges are for a tagged mode, in place of the header".into(),
                );
            }
            let all = a.ranges.iter().chain(&a.zero).chain(&a.outer);
            if a.hex.as_ref().is_some_and(|h| {
                h.is_empty() || h.len() > 2 * MAX_AAD_HEX || hex::decode(h).is_err()
            }) {
                return Err(format!(
                    "constant additional data is 1 to {MAX_AAD_HEX} bytes of hex"
                ));
            }
            if (a.ranges.is_empty() && a.outer.is_empty() && a.hex.is_none())
                || a.ranges.len() + a.zero.len() + a.outer.len() > MAX_RANGES
            {
                return Err(format!("additional data is 1 to {MAX_RANGES} ranges"));
            }
            if !all.into_iter().all(|r| pos_ok(r.from) && pos_ok(r.to)) {
                return Err("additional data lies within the first or last 64 KiB".into());
            }
        }
        if self.aad_header && !aead {
            return Err("only a tagged mode authenticates its header".into());
        }
        match (aead, self.chunk, self.tag_at()) {
            (false, _, Some(_)) => Err("only a tagged mode has a tag".into()),
            (true, None, None) if self.mode == Mode::Siv => {
                Err("SIV's tag comes before its ciphertext: the header holds it".into())
            }
            (true, None, None) => Err("the tag is somewhere: say where".into()),
            (true, Some(_), Some(_)) => Err("in chunks, each chunk's tag lies by its chunk".into()),
            (_, _, Some(tag)) if !pos_ok(tag) => {
                Err("the tag is within the first or last 64 KiB".into())
            }
            _ => Ok(()),
        }
    }

    pub(super) fn chunk_ok(&self, c: Chunk) -> std::result::Result<(), String> {
        let aead = self.aead();
        let tl = if aead { self.tag_len() } else { 0 };
        match c.size_at {
            Some(at) => size_at_ok(at, c.size, self.header)?,
            None => chunk_size_ok(c.plain_size(tl), self.mode, self.bs())?,
        }
        if c.counts_tag && (!aead || c.size <= tl || c.size_at.is_some()) {
            return Err(
                "a chunk size that counts its tag is a tagged mode's, larger than it".into(),
            );
        }
        if c.first > u64::from(u32::MAX) {
            return Err("chunks are numbered from a 32-bit number".into());
        }
        if (c.tags != Tags::AfterChunk) && !aead {
            return Err("only a tagged mode's chunks have tags".into());
        }
        let no_iv = matches!(self.mode, Mode::Ecb | Mode::Xts) || self.iv_len() == 0;
        if c.nonce == Step::Stored && (self.iv != Iv::Zero || no_iv) {
            return Err(
                "chunks that store their own nonces have no other (and ECB, XTS and RC4 have none)"
                    .into(),
            );
        }
        if c.nonce != Step::Stored && self.iv_len() > 0 && self.iv_len() < 8 && c.rule.is_none() {
            return Err("a nonce under 8 bytes steps by a rule of its own".into());
        }
        if self.mode == Mode::Xts && self.xts.is_some_and(|x| x.sector != c.size) {
            return Err("XTS in chunks takes each chunk as a sector".into());
        }
        if let Some(rule) = c.rule
            && (c.nonce == Step::Stored
                || !(1..=16).contains(&rule.width)
                || rule.at.saturating_add(rule.width) > self.iv_len())
        {
            return Err(
                "a nonce rule steps 1 to 16 bytes within a nonce the chunks do not store".into(),
            );
        }
        if c.table.is_some() && c.prefix.is_some() {
            return Err("chunk sizes are in a table or before each chunk, not both".into());
        }
        if (c.table.is_some() || c.prefix.is_some()) && (c.size == 0 || c.size_at.is_some()) {
            return Err("chunks with stored sizes still say the size to write them in".into());
        }
        if c.prefix.is_some() && c.tags == Tags::End {
            return Err("chunks with a length before each keep their tags by them".into());
        }
        if let Some(p) = c.prefix
            && !p.ok()
        {
            return Err("a chunk length is 1, 2, 4 or 8 bytes".into());
        }
        if let Some(t) = c.table
            && (!t.count.ok() || !t.entry.ok() || t.pos.from_end || t.pos.at >= self.header)
        {
            return Err("a chunk table lies in the header, its numbers 1, 2, 4 or 8 bytes".into());
        }
        Ok(())
    }
}

pub(super) fn chunk_size_ok(size: usize, mode: Mode, bs: usize) -> std::result::Result<(), String> {
    if !(MIN_CHUNK..=MAX_CHUNK).contains(&size) {
        return Err(format!("a chunk is {MIN_CHUNK} to {MAX_CHUNK} bytes"));
    }
    if mode.whole_blocks() && !size.is_multiple_of(bs.max(1)) {
        return Err("ECB, CBC, PCBC and IGE chunks are whole blocks".into());
    }
    Ok(())
}

/// A chunk size read from the header: from its start, within it (so writing back keeps it), bounded.
fn size_at_ok(at: ChunkSizeAt, size: usize, header: usize) -> std::result::Result<(), String> {
    if size != 0 {
        return Err("a chunk has a size or reads it from the header, not both".into());
    }
    if !matches!(at.width, 2 | 4 | 8)
        || at.pos.from_end
        || at.pos.at.saturating_add(at.width) > header
    {
        return Err("a chunk size field is 2, 4 or 8 bytes within the header".into());
    }
    if at.min < MIN_CHUNK || at.max > MAX_CHUNK || at.min > at.max {
        return Err(format!(
            "a chunk size field's bounds lie within {MIN_CHUNK} to {MAX_CHUNK} bytes"
        ));
    }
    Ok(())
}

/// An HKDF info chosen by a header byte: within the header, its keys one byte each, its texts bounded.
fn by_ok(by: &InfoBy, info: &str, header: usize) -> std::result::Result<(), String> {
    if !info.is_empty() {
        return Err("an HKDF info is stated or read from the header, not both".into());
    }
    if by.at >= header {
        return Err("an HKDF info byte lies within the header".into());
    }
    if by.values.is_empty() || by.values.len() > 16 {
        return Err("an HKDF info byte names 1 to 16 values".into());
    }
    if by.values.iter().any(|(k, v)| k.len() != 1 || v.len() > 256) {
        return Err(
            "an HKDF info byte's values are one character each, their texts at most 256".into(),
        );
    }
    Ok(())
}

/// Whether two spans overlap: each `len` bytes at a position, from the start onward or from the end backward (across
/// anchors, the header and trailer keep them apart).
fn overlaps((p, n): (Pos, usize), (q, m): (Pos, usize)) -> bool {
    let span = |p: Pos, n: usize| match p.from_end {
        false => (p.at, p.at.saturating_add(n)),
        true => (p.at.saturating_sub(n), p.at),
    };
    let ((a, b), (c, d)) = (span(p, n), span(q, m));
    p.from_end == q.from_end && a < d && c < b
}
