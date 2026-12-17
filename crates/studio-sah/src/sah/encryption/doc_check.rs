//! A recipe's layers checked before anything runs: their limits, the roles they name, and the work they cost.

use super::*;

/// Every layer of a list checked, nested lists within, their key steps' cost added to `cost` and their count to `all`.
pub(super) fn layers_ok(
    list: &[Layer],
    names: &Names,
    cost: &mut Cost,
    all: &mut usize,
    depth: usize,
) -> std::result::Result<(), String> {
    if list.is_empty() || list.len() > MAX_LAYERS {
        return Err(format!(
            "a recipe has 1 to {MAX_LAYERS} layers in each list"
        ));
    }
    if depth > MAX_NESTING {
        return Err(format!("layers nest at most {MAX_NESTING} deep"));
    }
    *all += list.len();
    if *all > MAX_ALL_LAYERS {
        return Err(format!(
            "a recipe has at most {MAX_ALL_LAYERS} layers in all"
        ));
    }
    for layer in list {
        layer_ok(layer, names, cost, all, depth)?;
    }
    Ok(())
}

pub(super) fn key_role(names: &Names, what: &str) -> std::result::Result<(), String> {
    match names.roles.iter().any(|r| r == "key") {
        true => Ok(()),
        false => Err(format!("{what} with no key steps takes the `key` role")),
    }
}

pub(super) fn layer_ok(
    layer: &Layer,
    names: &Names,
    cost: &mut Cost,
    all: &mut usize,
    depth: usize,
) -> std::result::Result<(), String> {
    match layer {
        Layer::Cipher {
            recipe,
            key,
            iv,
            sbox,
        } => {
            recipe.check()?;
            cost.work = cost.work.saturating_add(recipe.setup_work());
            steps::steps_ok(key, names, cost, 0)?;
            steps::steps_ok(iv, names, cost, 0)?;
            steps::steps_ok(sbox, names, cost, 0)?;
            steps::digested_ok(iv, "an IV")?;
            if !iv.is_empty() && recipe.iv != Iv::FromKey {
                return Err("IV steps need a recipe that takes its IV from the key file".into());
            }
            if key.is_empty() {
                key_role(names, "a cipher layer")?;
            }
            let aes_family = matches!(
                recipe.cipher.cipher,
                studio_crypt::block::CipherId::Aes | studio_crypt::block::CipherId::Rijndael
            );
            if !sbox.is_empty() && (recipe.stream.is_some() || !aes_family) {
                return Err("an S-box is for AES or Rijndael".into());
            }
        }
        Layer::Codec { codec, size } => {
            codec.codec().validate().map_err(|e| e.to_string())?;
            if size.is_some_and(|s| !s.ok()) {
                return Err("a codec's size field is 1, 2, 4 or 8 bytes".into());
            }
        }
        Layer::Frame { head, tail, align } => layers::frame_ok(head, tail, *align)?,
        Layer::MinSize { min, layers: inner } => {
            if !(1..=MAX_OUTPUT).contains(min) {
                return Err(format!("a size bound is 1 to {MAX_OUTPUT} bytes"));
            }
            layers_ok(inner, names, cost, all, depth + 1)?;
        }
        Layer::Xor { with } => {
            // A key's bytes never reach the data: xored in, they would be readable from the output.
            if steps::mentions_role(with) {
                return Err("a xor layer cannot take a role's key bytes".into());
            }
            steps::bytes_ok(with, names)?;
        }
        Layer::Reverse { .. } => {}
        Layer::Bytewise { scheme, key } => {
            let ok = match scheme {
                Scheme::RotateLeft { bits } => *bits < 8,
                Scheme::Lcg { shift, .. } => *shift < 4,
                Scheme::Xorshift32 { seed } => *seed != 0,
                Scheme::SwapBytes { width } => matches!(width, 2 | 4 | 8),
                Scheme::AddRotate { bits } => *bits < 8,
                Scheme::Prng {
                    generator, seed, ..
                } => match generator {
                    Gen::Lcg { shift, .. } => *shift < 4,
                    Gen::Xorshift32 => *seed != Some(0),
                    Gen::Mt19937 => true,
                },
                _ => true,
            };
            if !ok {
                return Err(
                    "a bytewise rotation is 0 to 7 bits, a byte swap of 2, 4 or 8 bytes, an LCG's shift 0 to 3, a \
                     xorshift's seed not 0"
                        .into(),
                );
            }
            match (scheme.keyed(), key.is_empty()) {
                (true, true) => key_role(names, "a bytewise layer")?,
                (false, false) => return Err("this bytewise cipher takes no key".into()),
                _ => steps::steps_ok(key, names, cost, 0)?,
            }
        }
        Layer::Armor { text } => text.check()?,
        Layer::Shuffle { block, order, key } => {
            if !(1..=MAX_CHUNK).contains(block) {
                return Err(format!("a shuffled block is 1 to {MAX_CHUNK} bytes"));
            }
            match order {
                Order::Table { count, entry } if !count.ok() || !entry.ok() => {
                    return Err("a block table's numbers are 1, 2, 4 or 8 bytes".into());
                }
                Order::Stride { step: 0 } => return Err("a stride is 1 or more".into()),
                Order::Deal { ways: 0 } => return Err("a deal is into 1 pile or more".into()),
                Order::Keyed { hash } if studio_crypt::hash::hmac(*hash, b"", &[]).is_err() => {
                    return Err("a keyed order's hash is a cryptographic hash".into());
                }
                _ => {}
            }
            match (matches!(order, Order::Keyed { .. }), key.is_empty()) {
                (true, true) => key_role(names, "a keyed order")?,
                (false, false) => return Err("only a keyed order takes a key".into()),
                (true, false) if steps::reads_file(key) => {
                    return Err("a keyed order's key steps read no byte of the file".into());
                }
                (true, false) => steps::steps_ok(key, names, cost, 0)?,
                _ => {}
            }
        }
        Layer::Partial {
            ranges,
            joined,
            layers: inner,
        } => {
            ranges_ok(ranges)?;
            // Inner layers that change a range's length open by splicing; such a file is read only
            // (Layer::read_only_reason).
            // Keys made from a range's own bytes are made again for each range: their work counts that many times.
            let mut each = Cost::default();
            layers_ok(inner, names, &mut each, all, depth + 1)?;
            let times = match (layers::keyed_by_bytes(inner), joined, ranges) {
                (false, _, _) | (true, true, _) => 1,
                (true, false, Ranges::List { ranges }) => ranges.len() as u64,
                (true, false, Ranges::Every { .. }) => layers::MAX_RUNS as u64,
                (true, false, Ranges::First { .. } | Ranges::From { .. }) => 1,
            };
            cost.work = cost.work.saturating_add(each.work.saturating_mul(times));
            cost.rounds = cost
                .rounds
                .saturating_add(each.rounds.saturating_mul(times));
            steps::cost_ok(cost)?;
        }
        Layer::Group { layers: inner } => layers_ok(inner, names, cost, all, depth + 1)?,
        Layer::Script {
            source,
            lang,
            roles,
        } => {
            if *lang == ScriptLang::Rhai && source.len() > MAX_SCRIPT {
                return Err(format!("a Rhai script is at most {MAX_SCRIPT} bytes"));
            }
            if roles.len() > MAX_ROLES || !roles.iter().all(|r| names.roles.contains(r)) {
                return Err("a script's roles are some of the recipe's roles".into());
            }
            script_layer::check(source, *lang)?;
        }
    }
    Ok(())
}

pub(super) fn ranges_ok(ranges: &Ranges) -> std::result::Result<(), String> {
    let pos_ok = |p: &Pos| p.at <= MAX_OFFSET;
    let ok = match ranges {
        Ranges::First { len } => (1..=MAX_OUTPUT).contains(len),
        Ranges::Every { block, len, start } => {
            (1..=MAX_CHUNK).contains(block) && (1..=*block).contains(len) && *start <= MAX_OFFSET
        }
        Ranges::List { ranges } => {
            (1..=MAX_RANGES).contains(&ranges.len())
                && ranges.iter().all(|r| pos_ok(&r.from) && pos_ok(&r.to))
        }
        Ranges::From { pos } => pos_ok(pos),
    };
    match ok {
        true => Ok(()),
        false => Err(format!(
            "a partial layer's ranges are 1 to {MAX_RANGES}, each 1 byte or more, within {MAX_OFFSET} of an end"
        )),
    }
}
