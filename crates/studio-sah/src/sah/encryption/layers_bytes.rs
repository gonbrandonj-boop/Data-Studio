//! Layers over the bytes themselves: xor, reverse, bytewise ciphers and shuffled blocks, and keys read from the
//! file they change.

use super::*;

pub(super) fn xor(data: &[u8], pattern: &[u8]) -> Result<Data, String> {
    if pattern.is_empty() {
        return Err("an empty xor pattern".into());
    }
    Ok(Zeroizing::new(
        data.iter()
            .zip(pattern.iter().cycle())
            .map(|(a, b)| a ^ b)
            .collect(),
    ))
}

pub(super) fn reverse(data: &[u8], bits: bool) -> Data {
    Zeroizing::new(
        data.iter()
            .rev()
            .map(|b| if bits { b.reverse_bits() } else { *b })
            .collect(),
    )
}

/// The file bytes `with` reads.
pub(super) fn spans_of_bytes(with: &Bytes) -> Vec<(super::super::recipe::Pos, usize)> {
    let mut out = Vec::new();
    super::super::steps::each_source(with, &mut |b| {
        if let Bytes::File { pos, len, .. } = b {
            out.push((*pos, *len));
        }
    });
    out
}

/// The file bytes `steps` read.
pub(super) fn spans_of_steps(steps: &[KeyStep]) -> Vec<(super::super::recipe::Pos, usize)> {
    let mut out = Vec::new();
    super::super::steps::each_bytes(steps, &mut |b| {
        if let Bytes::File { pos, len, .. } = b {
            out.push((*pos, *len));
        }
    });
    out
}

/// A xor or bytewise key made by `make` from the bytes it reads: when it reads `spans` of the file, from the bytes of
/// the partial layer it lies in (else its own), kept to write the file back with, and said read only when those bytes
/// are ones the layer changes.
pub(super) fn file_key(
    spans: &[(super::super::recipe::Pos, usize)],
    data: &[u8],
    run: &Run,
    make: impl FnOnce(&[u8]) -> Result<Data, String>,
) -> Result<(Data, Kept), String> {
    if spans.is_empty() {
        return Ok((make(data)?, Kept::None));
    }
    let outer = run.outer.borrow();
    let (source, changed): (&[u8], Vec<std::ops::Range<usize>>) = match outer.last() {
        Some((src, ranges)) => (src, ranges.clone()),
        None => (data, std::iter::once(0..data.len()).collect()),
    };
    let key = make(source)?;
    let inside = spans.iter().any(|(pos, len)| {
        pos.offset(source.len()).is_none_or(|at| {
            let span = at..at.saturating_add(*len);
            changed
                .iter()
                .any(|r| span.start < r.end && r.start < span.end)
        })
    });
    let read_only = inside.then(|| {
        "a xor or bytewise layer reads its key from bytes it changes, so a save could not keep them: it opens read only"
            .to_string()
    });
    Ok((key.clone(), Kept::Key { key, read_only }))
}

/// The key a xor or bytewise layer writes back with: the one read from the file when it reads one (refused when it
/// cannot be kept), else made again by `make`.
pub(super) fn key_again(
    spans: &[(super::super::recipe::Pos, usize)],
    kept: &Kept,
    make: impl FnOnce() -> Result<Data, String>,
) -> Result<Data, String> {
    if spans.is_empty() {
        return make();
    }
    match kept {
        Kept::Key {
            read_only: Some(why),
            ..
        } => Err(why.clone()),
        Kept::Key { key, .. } => Ok(key.clone()),
        _ => Err("its key is read from the file, and this was not read with it".into()),
    }
}

pub(super) fn bytewise_run(
    scheme: &Scheme,
    key: &[u8],
    data: &[u8],
    encrypt: bool,
) -> Result<Data, String> {
    if let Scheme::Prng {
        generator,
        seed,
        combine,
    } = scheme
    {
        return prng_run(*generator, *seed, *combine, key, data, encrypt);
    }
    if let Scheme::Xxtea { big_endian } = scheme {
        return xxtea_run(*big_endian, key, data, encrypt);
    }
    if let Some(out) = transform(scheme, key, data, encrypt) {
        return out;
    }
    let secret = match scheme.keyed() {
        true => Some(SecretBytes::new(key).map_err(|_| "a bytewise key is 1 to 4096 bytes")?),
        false => None,
    };
    let scheme = scheme
        .with(secret)
        .ok_or("this bytewise cipher takes no such key")?;
    let mut out = Zeroizing::new(data.to_vec());
    match encrypt {
        true => bytewise::encrypt(&scheme, &mut out),
        false => bytewise::decrypt(&scheme, &mut out),
    }
    .map_err(|e| {
        let mut why = e.to_string();
        cut(&mut why, 120);
        why
    })?;
    Ok(out)
}

/// [`Scheme::Sbox`], [`Scheme::SwapBytes`], [`Scheme::AddRotate`] and [`Scheme::Delta`] over `data`; `None` for the
/// other schemes.
fn transform(
    scheme: &Scheme,
    key: &[u8],
    data: &[u8],
    encrypt: bool,
) -> Option<Result<Data, String>> {
    if !matches!(
        scheme,
        Scheme::Sbox | Scheme::SwapBytes { .. } | Scheme::AddRotate { .. } | Scheme::Delta
    ) {
        return None;
    }
    let mut out = Zeroizing::new(data.to_vec());
    match scheme {
        Scheme::Sbox => {
            let table: &[u8; 256] = match key.try_into() {
                Ok(t) => t,
                Err(_) => return Some(Err("an S-box key is 256 bytes".into())),
            };
            let mut inverse = Zeroizing::new([0u8; 256]);
            let mut seen = [false; 256];
            for (i, &t) in table.iter().enumerate() {
                if std::mem::replace(&mut seen[usize::from(t)], true) {
                    return Some(Err("an S-box key is a permutation of the 256 bytes".into()));
                }
                inverse[usize::from(t)] = i as u8;
            }
            let map = if encrypt { table } else { &*inverse };
            out.iter_mut().for_each(|b| *b = map[usize::from(*b)]);
        }
        Scheme::SwapBytes { width } => {
            out.chunks_exact_mut((*width).max(1))
                .for_each(<[u8]>::reverse);
        }
        Scheme::AddRotate { bits } => {
            if key.is_empty() {
                return Some(Err("an add-and-rotate key is 1 byte or more".into()));
            }
            let r = u32::from(*bits & 7);
            for (b, k) in out.iter_mut().zip(key.iter().cycle()) {
                *b = match encrypt {
                    true => b.wrapping_add(*k).rotate_left(r),
                    false => b.rotate_right(r).wrapping_sub(*k),
                };
            }
        }
        Scheme::Delta => {
            let mut prev = 0u8;
            for b in out.iter_mut() {
                let p = match encrypt {
                    true => std::mem::replace(b, b.wrapping_sub(prev)),
                    false => {
                        *b = b.wrapping_add(prev);
                        *b
                    }
                };
                prev = p;
            }
        }
        _ => return None,
    }
    Some(Ok(out))
}

/// [`Scheme::Xxtea`] over `data` as one block.
fn xxtea_run(big_endian: bool, key: &[u8], data: &[u8], encrypt: bool) -> Result<Data, String> {
    let mut k: Zeroizing<[u8; 16]> =
        Zeroizing::new(key.try_into().map_err(|_| "an XXTEA key is 16 bytes")?);
    let mut out = Zeroizing::new(data.to_vec());
    if big_endian {
        k.chunks_mut(4).for_each(<[u8]>::reverse);
        out.chunks_mut(4).for_each(<[u8]>::reverse);
    }
    match encrypt {
        true => studio_crypt::block::xxtea_encrypt(&mut out, &k),
        false => studio_crypt::block::xxtea_decrypt(&mut out, &k),
    }
    .map_err(|e| e.to_string())?;
    if big_endian {
        out.chunks_mut(4).for_each(<[u8]>::reverse);
    }
    Ok(out)
}

/// [`Scheme::Prng`] over `data`: the generator's bytes made by its bytewise scheme over zeros, then combined.
fn prng_run(
    generator: Gen,
    seed: Option<u32>,
    combine: Combine,
    key: &[u8],
    data: &[u8],
    encrypt: bool,
) -> Result<Data, String> {
    let seed = match seed {
        Some(s) => s,
        None => u32::from_le_bytes(
            key.get(..4)
                .and_then(|k| k.try_into().ok())
                .ok_or("a generator's seed from its key takes 4 key bytes")?,
        ),
    };
    let scheme = match generator {
        Gen::Lcg { mul, inc, shift } => ByteScheme::Lcg {
            mul,
            inc,
            seed,
            shift,
        },
        Gen::Xorshift32 => ByteScheme::Xorshift32 { seed },
        Gen::Mt19937 => ByteScheme::Mt19937 { seed },
    };
    let mut ks = Zeroizing::new(vec![0u8; data.len()]);
    bytewise::encrypt(&scheme, &mut ks).map_err(|e| e.to_string())?;
    let add = match (combine, encrypt) {
        (Combine::Xor, _) => None,
        (Combine::Add, true) | (Combine::Sub, false) => Some(true),
        (Combine::Add, false) | (Combine::Sub, true) => Some(false),
    };
    Ok(Zeroizing::new(
        data.iter()
            .zip(ks.iter())
            .map(|(&p, &k)| match add {
                None => p ^ k,
                Some(true) => p.wrapping_add(k),
                Some(false) => p.wrapping_sub(k),
            })
            .collect(),
    ))
}

pub(super) fn gcd(a: usize, b: usize) -> usize {
    if b == 0 { a } else { gcd(b, a % b) }
}

/// A keyed order's key (none for the others): its steps read no byte of the file.
pub(super) fn shuffle_key(
    order: Order,
    key: &[KeyStep],
    run: &Run,
    data: &[u8],
) -> Result<Data, String> {
    match order {
        Order::Keyed { .. } => run_steps_once(key, run, data, true),
        _ => Ok(Zeroizing::new(Vec::new())),
    }
}

/// The order's plain block for each stored block, of `n` (`key` a keyed order's).
pub(super) fn order_of(order: Order, n: usize, key: &[u8]) -> Result<Vec<usize>, String> {
    Ok(match order {
        Order::Reverse => (0..n).rev().collect(),
        Order::Stride { step } => {
            if n > 1 && gcd(step % n, n) != 1 {
                return Err("its stride shares a factor with the block count".into());
            }
            (0..n)
                .map(|j| ((j as u128 * step as u128) % n.max(1) as u128) as usize)
                .collect()
        }
        Order::XorIndex { with } => (0..n)
            .map(|j| if (j ^ with) < n { j ^ with } else { j })
            .collect(),
        Order::Table { .. } => (0..n).collect(),
        Order::Deal { ways } => (0..ways.min(n))
            .flat_map(|r| (r..n).step_by(ways.max(1)))
            .collect(),
        Order::Keyed { hash } => {
            super::super::budget::charge(n as u64)?;
            let mut tagged = (0..n)
                .map(|i| {
                    let tag = studio_crypt::hash::hmac(hash, key, &[&(i as u32).to_le_bytes()])
                        .map_err(|e| e.to_string())?;
                    Ok((tag, i))
                })
                .collect::<Result<Vec<_>, String>>()?;
            tagged.sort();
            tagged.into_iter().map(|(_, i)| i).collect()
        }
    })
}

/// How many whole blocks of `block` bytes `len` bytes hold, within the bound.
fn blocks(block: usize, len: usize) -> Result<usize, String> {
    if block == 0 {
        return Err("a shuffle's block is 1 byte or more".into());
    }
    let n = len / block;
    if n > MAX_BLOCKS {
        return Err("it has too many blocks".into());
    }
    Ok(n)
}

/// A shuffled layer's blocks put back in order; the table it held, kept.
pub(super) fn unshuffle(
    block: usize,
    order: Order,
    data: &[u8],
    key: &[u8],
) -> Result<(Data, Option<Vec<u32>>), String> {
    blocks(block, 0)?;
    let (perm, body, table) = match order {
        Order::Table { count, entry } => {
            let n = count
                .read(
                    data.get(..count.width)
                        .ok_or("its table lies outside the bytes")?,
                )
                .ok_or("its table count does not read")?;
            let n = usize::try_from(n)
                .ok()
                .filter(|&n| n <= MAX_BLOCKS)
                .ok_or("its table count is past the bound")?;
            let end = n
                .checked_mul(entry.width)
                .and_then(|t| t.checked_add(count.width))
                .filter(|&e| e <= data.len())
                .ok_or("its table lies outside the bytes")?;
            let perm: Vec<usize> = data[count.width..end]
                .chunks(entry.width)
                .map(|e| entry.read(e).and_then(|v| usize::try_from(v).ok()))
                .collect::<Option<_>>()
                .ok_or("its table does not read")?;
            let body = &data[end..];
            if body.len() / block != n || !is_permutation(&perm) {
                return Err("its table is not an order of its blocks".into());
            }
            let kept = perm.iter().map(|&p| p as u32).collect();
            (perm, body, Some(kept))
        }
        _ => (
            order_of(order, blocks(block, data.len())?, key)?,
            data,
            None,
        ),
    };
    let mut out = Zeroizing::new(body.to_vec());
    for (j, &p) in perm.iter().enumerate() {
        out[p * block..(p + 1) * block].copy_from_slice(&body[j * block..(j + 1) * block]);
    }
    Ok((out, table))
}

pub(super) fn is_permutation(perm: &[usize]) -> bool {
    let mut seen = vec![false; perm.len()];
    perm.iter()
        .all(|&p| p < seen.len() && !std::mem::replace(&mut seen[p], true))
}

pub(super) fn shuffle(
    block: usize,
    order: Order,
    data: &[u8],
    table: Option<&[u32]>,
    key: &[u8],
) -> Result<Data, String> {
    let n = blocks(block, data.len())?;
    let perm: Vec<usize> = match (order, table) {
        // The table read is kept only while it is still an order of these blocks.
        (Order::Table { .. }, Some(t)) if t.len() == n => {
            let kept: Vec<usize> = t.iter().map(|&p| p as usize).collect();
            match is_permutation(&kept) {
                true => kept,
                false => order_of(order, n, key)?,
            }
        }
        _ => order_of(order, n, key)?,
    };
    let mut out = Zeroizing::new(Vec::with_capacity(data.len() + 16));
    if let Order::Table { count, entry } = order {
        out.extend(
            count
                .write(n as u64)
                .ok_or("its block count does not fit its table")?,
        );
        for &p in &perm {
            out.extend(
                entry
                    .write(p as u64)
                    .ok_or("a block number does not fit its table")?,
            );
        }
    }
    let at = out.len();
    out.extend_from_slice(data);
    for (j, &p) in perm.iter().enumerate() {
        out[at + j * block..at + (j + 1) * block]
            .copy_from_slice(&data[p * block..(p + 1) * block]);
    }
    Ok(out)
}
