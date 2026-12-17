//! Cipher layers: their key, IV and S-box from their steps, and the cipher read and written back.

use super::*;

/// The S-box its steps make: 256 bytes.
pub(crate) fn sbox_of(
    steps: &[KeyStep],
    run: &Run,
    file: &[u8],
) -> Result<Option<SboxBytes>, String> {
    if steps.is_empty() {
        return Ok(None);
    }
    let bytes = run_steps_once(steps, run, file, false)?;
    let table: [u8; 256] = bytes[..].try_into().map_err(|_| "an S-box is 256 bytes")?;
    Ok(Some(SboxBytes(std::sync::Arc::new(Zeroizing::new(table)))))
}

/// The IV the steps make (its first `len` bytes: the cipher's and mode's, a block at least), none when there are none.
pub(super) fn iv_of(
    steps: &[KeyStep],
    run: &Run,
    file: &[u8],
    len: usize,
) -> Result<Option<super::super::recipe::KeyIv>, String> {
    if steps.is_empty() {
        return Ok(None);
    }
    let bytes = run_steps_once(steps, run, file, false)?;
    let first = bytes
        .get(..len)
        .ok_or_else(|| format!("IV steps make fewer than {len} bytes"))?;
    Ok(Some(Zeroizing::new(first.to_vec())))
}

/// The additional data a recipe reads from the bytes of the partial layer it lies in ([`super::super::recipe::Aad::outer`]):
/// none when it reads none; refused outside a partial layer, or over bytes that layer changes (written back, they
/// would read otherwise).
fn outer_aad(recipe: &Recipe, run: &Run) -> Result<Option<Vec<u8>>, String> {
    let Some(a) = recipe.aad.as_ref().filter(|a| !a.outer.is_empty()) else {
        return Ok(None);
    };
    let outer = run.outer.borrow();
    let (bytes, changed) = outer
        .last()
        .ok_or("its additional data of the bytes around it is read inside a partial layer only")?;
    let mut out = Vec::new();
    for r in &a.outer {
        let r = r
            .resolve(bytes.len())
            .ok_or("its additional data lies outside the bytes around it")?;
        if changed.iter().any(|c| c.start < r.end && r.start < c.end) {
            return Err("its additional data lies in bytes its partial layer changes".into());
        }
        out.extend_from_slice(&bytes[r]);
    }
    Ok(Some(out))
}

/// XTS's first unit set from the entry's offset ([`Recipe::unit_from_offset`]).
fn unit_from_offset(recipe: &mut std::borrow::Cow<'_, Recipe>, run: &Run) -> Result<(), String> {
    let Some(div) = recipe.unit_from_offset.filter(|&d| d > 0) else {
        return Ok(());
    };
    let entry =
        run.ctx.entry.as_ref().ok_or(
            "a first unit from the entry's offset is read only by a recipe for its entries",
        )?;
    if let Some(x) = recipe.to_mut().xts.as_mut() {
        x.first = entry.offset / div;
    }
    Ok(())
}

pub(super) fn mac_keys<'a>(input: &'a [u8], key: &'a [u8]) -> super::super::mac::MacKeys<'a> {
    super::super::mac::MacKeys {
        input,
        whole: input,
        aes: key,
    }
}

/// A cipher layer's key input, key and IV for `file`; made once an open when nothing of them reads `file` (a partial
/// layer's ranges share them).
pub(crate) fn derive(
    recipe: &Recipe,
    key: &[KeyStep],
    iv: &[KeyStep],
    file: &[u8],
    run: &Run,
) -> Result<(Data, Derived), String> {
    let input = run_steps_once(key, run, file, true)?;
    let id = std::ptr::from_ref(recipe) as usize;
    let constant = !reads_file(key) && !reads_file(iv) && !recipe.kdf_reads_file();
    if constant && let Some((_, d)) = run.keys.borrow().iter().find(|(i, _)| *i == id) {
        return Ok((input, d.clone()));
    }
    let key_iv = iv_of(iv, run, file, recipe.stated_iv_len())?;
    super::super::budget::charge(recipe.kdf_work())?;
    let k = recipe
        .key_why(&input, file)
        .map_err(|why| format!("its key could not be made: {why}"))?;
    if super::super::steps::tainted(key, true) {
        run.saw_key(&k);
        run.taint.add(&k, super::super::leak::Kind::Key);
    }
    let d = Derived {
        iv: recipe.key_iv(&input, file, &k, key_iv.as_deref().map(|v| &v[..])),
        key: k,
    };
    if constant && run.keys.borrow().len() < super::super::steps::MAX_KEPT {
        run.keys.borrow_mut().push((id, d.clone()));
    }
    Ok((input, d))
}

pub(super) fn open_cipher(
    recipe: &Recipe,
    key: &[KeyStep],
    iv: &[KeyStep],
    sbox: &[KeyStep],
    data: &[u8],
    run: &Run,
) -> Result<(Data, Kept), String> {
    // What the recipe reads from the header, said in words before anything is decrypted.
    let inner = super::super::text::inner(recipe.text, data).ok_or("its text does not decode")?;
    recipe.for_file(&inner)?;
    let (input, d) = derive(recipe, key, iv, data, run)?;
    let mut recipe = std::borrow::Cow::Borrowed(recipe);
    if let Some(s) = sbox_of(sbox, run, data)? {
        recipe.to_mut().sbox = Some(s);
    }
    if let Some(aad) = outer_aad(&recipe, run)? {
        recipe.to_mut().outer_aad = Some(aad);
    }
    unit_from_offset(&mut recipe, run)?;
    if !super::super::mac::checks(&recipe, &inner, &mac_keys(&input, &d.key)) {
        return Err("its HMAC does not check (a wrong key, or the file was changed)".into());
    }
    let plain = recipe
        .decrypt(data, &d.key, d.iv.as_deref().map(|v| &v[..]))
        .ok_or("it does not decrypt (a wrong key, or not this recipe)")?;
    let (head, tail) = recipe
        .ends(data)
        .ok_or("its header and trailer do not fit")?;
    // A tag says the whole file is right only outside any partial layer (there it checks one part), over all of its
    // data, and when every layer opened before it kept the bytes' length and order.
    if let Some(label) = recipe.tag_label(Some(inner.len()))
        && run.partial.get() == 0
        && run.clean.get()
    {
        run.tagged.set(true);
        // Chunk tags each check their chunk; only an authenticated count or size says none was cut off the end.
        run.unbound
            .set(label == super::super::doc::Verification::VerifiedChunks);
    }
    Ok((plain, Kept::Cipher { head, tail }))
}

#[allow(clippy::too_many_arguments)]
pub(super) fn seal_cipher(
    recipe: &Recipe,
    key: &[KeyStep],
    iv: &[KeyStep],
    sbox: &[KeyStep],
    head: &[u8],
    tail: &[u8],
    data: &[u8],
    run: &Run,
) -> Result<Data, String> {
    // Salts the key steps read from the header or trailer are made anew, unless pinned.
    let (head_was, tail_was) = (head, tail);
    let (mut head, mut tail) = (head.to_vec(), tail.to_vec());
    let mut spans = Vec::new();
    fresh_spans(key, &mut spans);
    fresh_spans(iv, &mut spans);
    for (pos, len) in spans {
        let place = match pos.from_end {
            false => head.get_mut(pos.at..pos.at.saturating_add(len)),
            true => {
                let at = tail.len().checked_sub(pos.at);
                at.and_then(|a| tail.get_mut(a..a.checked_add(len)?))
            }
        };
        // A salt the save cannot make anew where the file keeps it would be read from bytes it does not keep.
        let bytes = place.ok_or("a salt its key steps read lies outside its header and trailer")?;
        super::super::cipher::fill_random(bytes).map_err(|e| e.to_string())?;
    }
    let base = recipe;
    let mut recipe = std::borrow::Cow::Borrowed(recipe);
    if let Some(s) = sbox_of(sbox, run, &head)? {
        recipe.to_mut().sbox = Some(s);
    }
    if let Some(aad) = outer_aad(&recipe, run)? {
        recipe.to_mut().outer_aad = Some(aad);
    }
    unit_from_offset(&mut recipe, run)?;
    // Key and IV steps that read the file read it as written (a new salt). Why one could not be made (its budget
    // spent) is the save's reason, not the cipher's.
    let failed = std::cell::RefCell::new(None);
    let make = |file: &[u8]| match derive(base, key, iv, file, run) {
        Ok((_, d)) => Some((d.key, d.iv)),
        Err(why) => {
            failed.borrow_mut().get_or_insert(why);
            None
        }
    };
    let sealed = recipe.encrypt(&head, &tail, &make, data);
    if let Some(why) = failed.take() {
        return Err(why);
    }
    let mut sealed = sealed.map_err(|e| e.to_string())?;
    if recipe.mac.is_some() {
        let file = recipe.outer(sealed.clone());
        let input = run_steps_once(key, run, &file, true)?;
        super::super::mac::seal(&recipe, &input, &input, &mut sealed, &|k| {
            run.taint.add(k, super::super::leak::Kind::Key);
        })?;
    }
    if run.taint.is_on()
        && let Some((new_head, new_tail)) = recipe.ends(&sealed)
    {
        written_anew(&new_head, head_was, run);
        written_anew(&new_tail, tail_was, run);
    }
    Ok(Zeroizing::new(recipe.outer(sealed)))
}

/// The fields of a header or trailer a save wrote anew (`new` where it is not `was`: an IV, salt, tag or MAC), with
/// 3 bytes either side, kept to check no 4 bytes of a derived key lie in them.
fn written_anew(new: &[u8], was: &[u8], run: &Run) {
    const EDGE: usize = 3;
    if new.len() != was.len() {
        run.taint.field(new);
        return;
    }
    let mut i = 0;
    while i < new.len() {
        if new[i] == was[i] {
            i += 1;
            continue;
        }
        let start = i;
        while i < new.len() && new[i] != was[i] {
            i += 1;
        }
        let (from, to) = (
            start.saturating_sub(EDGE),
            i.saturating_add(EDGE).min(new.len()),
        );
        run.taint.field_edged(&new[from..to], start - from, to - i);
    }
}
