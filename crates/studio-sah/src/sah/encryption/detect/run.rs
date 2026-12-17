//! Rung 4: the search itself. Each derivation of each key file ([`keys::Unit`]) with each pass of the space's modes is
//! a unit of work, ordered likeliest per cost first ([`order`]) and taken in order by a pool of threads; under each,
//! the cheap scan ([`scan`]), then each hit opened by the engine ([`solve`]). A derivation is made once for all its
//! passes. The found recipe is the one of the earliest work item (so a resumed or re-run search finds the same one).

use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::{Mutex, OnceLock};
use std::time::{Duration, Instant};

use zeroize::Zeroizing;

use super::build::Ctx;
use super::deep::{self, Checkpoint};
use super::hints::Hints;
use super::keys::{self, Unit};
use super::modes::ModeId;
use super::scan::{self, Hit, Material, Plan, Stepped};
use super::solve::{self, Found, NearMiss};
use super::space::{Space, StepKind, Transform};
use super::{Options, Outcome, QUICK_TIER, SHORTLIST, Stats};

/// How often a deep search saves its place: after this long, or this many derivations done, whichever comes first.
const SAVE_EVERY: Duration = Duration::from_secs(5);
const SAVE_EVERY_UNITS: usize = 64;
/// The most hits opened under one derivation (the likeliest first): more is noise, not a layout.
const MAX_HITS: usize = 64;

struct State {
    /// Which units since the saved place are done (whole, not cut off by a stop).
    done: Vec<bool>,
    cp: Checkpoint,
    found: Option<(usize, Found)>,
    last_save: Instant,
    /// Units done since the place was last saved.
    since_save: usize,
}

/// What the scan tries, for `file`, ordered by the hints.
fn plan<'a>(
    space: &'a Space,
    file: &'a [u8],
    hints: &Hints,
    options: &'a Options,
    meter: Option<&'a super::Meter>,
) -> Plan<'a> {
    let weight = |id: &str| {
        hints
            .modes
            .iter()
            .find(|w| w.value == id)
            .map_or(0.0, |w| w.weight)
    };
    let mut modes: Vec<(ModeId, &super::space::ModeSpec)> = space
        .modes
        .iter()
        .flat_map(|spec| ModeId::of(spec).into_iter().map(move |m| (m, spec)))
        .collect();
    modes.sort_by(|a, b| weight(&b.1.id).total_cmp(&weight(&a.1.id)));
    let cipher_weight = |i: usize| {
        let id = space.ciphers.get(i).map_or("", |c| c.id.as_str());
        hints
            .cipher_ids
            .iter()
            .find(|w| w.value == id)
            .map_or(0.0, |w| w.weight)
    };
    let mut ciphers: Vec<usize> = (0..space.ciphers.len()).collect();
    ciphers.sort_by(|&a, &b| cipher_weight(b).total_cmp(&cipher_weight(a)));
    let (likely, rest) = scan::starts(space, file);
    let mut starts: Vec<usize> = hints.header_len.iter().map(|w| w.value).collect();
    // Starts a hinted size field (and trailer) points to: the data ends where the field says, give or take a nonce
    // and tags.
    let n = file.len();
    for h in &hints.size_fields {
        let f = h.value;
        let Some(v) =
            super::build::read_size(file, f.pos.at, f.width, f.big_endian).filter(|v| *v <= n)
        else {
            continue;
        };
        let trailers: Vec<usize> = match hints.trailer_len.is_empty() {
            true => (0..=space.trailer_max).collect(),
            false => hints.trailer_len.iter().map(|t| t.value).collect(),
        };
        for t in trailers {
            let Some(end) = n.checked_sub(v + t) else {
                continue;
            };
            starts.extend(
                (end.saturating_sub(64)..=end)
                    .rev()
                    .filter(|d| *d >= f.pos.at + f.width),
            );
        }
    }
    // A quick search tries only the starts a size field points to, when one does.
    let only_likely = !options.deep && (!likely.is_empty() || !starts.is_empty());
    starts.extend(likely);
    if !only_likely {
        starts.extend(rest);
    }
    let mut seen = std::collections::HashSet::new();
    starts.retain(|d| seen.insert(*d));
    let mut steps: Vec<Option<Stepped>> = vec![None];
    for &n in space.chunks.derived_starts.iter().filter(|&&n| n != 0) {
        for &op in &space.chunks.derived_ops {
            for &width in &space.chunks.derived_widths {
                for big_endian in [true, false] {
                    steps.push(Some(Stepped {
                        op,
                        width,
                        big_endian,
                        n,
                    }));
                }
            }
        }
    }
    let strong: Vec<Transform> = [
        Transform::None,
        Transform::Zstd,
        Transform::Lz4Frame,
        Transform::Gzip,
    ]
    .into_iter()
    .filter(|t| space.transforms.contains(t))
    .collect();
    let heads = scan::Heads::of(starts.iter().map(|&d| file.get(d..d + 3)));
    let at16 = |a: Option<usize>| {
        a.and_then(|a| file.get(a..a + 16))
            .and_then(|b| b.try_into().ok())
            .map(u128::from_le_bytes)
    };
    let allowed = hinted_first(space.transforms.clone(), &hints.compression);
    Plan {
        acc: super::probe::Accept::new(&allowed),
        acc_strong: super::probe::Accept::new(&strong),
        cblk: starts.iter().map(|&d| at16(Some(d))).collect(),
        prev: starts.iter().map(|&d| at16(d.checked_sub(16))).collect(),
        space,
        file,
        modes,
        ciphers,
        starts,
        ends: scan::ends(space),
        allowed,
        patterns: scan::patterns(&strong),
        heads,
        steps,
        deep: options.deep,
        cancel: &options.cancel,
        meter,
        deadline: None,
        nonce_at: hints
            .nonce_offsets
            .iter()
            .filter_map(|w| match w.value.from_end {
                false => Some(w.value.at),
                true => file.len().checked_sub(w.value.at),
            })
            .collect(),
    }
}

/// `transforms` with those a hint names first (heaviest first), the rest as they were.
fn hinted_first(
    mut transforms: Vec<Transform>,
    hinted: &[super::hints::Weighted<String>],
) -> Vec<Transform> {
    let rank = |t: &Transform| {
        let name = serde_json::to_value(t).ok();
        hinted
            .iter()
            .position(|w| {
                name.as_ref().and_then(|n| n.as_str()).is_some_and(|n| {
                    n.eq_ignore_ascii_case(&w.value)
                        || (n == "lz4Frame" && w.value.eq_ignore_ascii_case("lz4"))
                })
            })
            .unwrap_or(usize::MAX)
    };
    transforms.sort_by_key(rank);
    transforms
}

#[cfg(test)]
pub(super) fn plan_for_test<'a>(
    space: &'a Space,
    file: &'a [u8],
    options: &'a Options,
) -> Plan<'a> {
    plan(space, file, &Hints::default(), options, None)
}

/// The search over `space` (rung 4), with the shortlist when nothing is found. A hinted xor over the encrypted bytes
/// is undone first and searched under (a recipe found so undoes it as its first layer); then the file as it is.
pub(super) fn search(
    space: &Space,
    file: &[u8],
    keys: &[Zeroizing<Vec<u8>>],
    reads: &(dyn Fn(&[u8]) -> Option<usize> + Sync),
    options: &Options,
    started: Instant,
) -> Result<Outcome, String> {
    let hints = options
        .evidence
        .iter()
        .fold(Hints::default(), |h, e| h.merged(e.hints(file)));
    // Chunk sizes a hint names are tried as the space's own.
    let mut widened = None;
    let extra: Vec<usize> = hints
        .chunk_size
        .iter()
        .map(|w| w.value)
        .filter(|n| {
            (16..=super::super::recipe::MAX_CHUNK).contains(n) && !space.chunks.sizes.contains(n)
        })
        .collect();
    if !extra.is_empty() {
        let mut s = space.clone();
        s.chunks.sizes.extend(extra);
        widened = Some(s);
    }
    let space = widened.as_ref().unwrap_or(space);
    if let Some(x) = xor_hint(&hints) {
        let undone = undo_xor(file, &x);
        let rest = Hints {
            bytewise: Vec::new(),
            ..hints.clone()
        };
        // shortcut: this pass keeps no checkpoint (the place file follows the file as it is), so a cancelled deep
        // search with a hinted xor redoes this pass when resumed.
        let pass = Options {
            checkpoint: None,
            ..options.clone()
        };
        let out = search_in(space, &undone, keys, reads, &pass, started, &rest)?;
        if let Some(found) = out.found.clone()
            && let Some(found) = with_xor(found, &x, file, keys, reads)
        {
            return Ok(Outcome {
                found: Some(found),
                ..out
            });
        }
    }
    search_in(space, file, keys, reads, options, started, &hints)
}

/// A hinted repeating xor over the encrypted bytes, from where it starts.
fn xor_hint(hints: &Hints) -> Option<super::hints::BytewiseLayer> {
    hints
        .bytewise
        .iter()
        .map(|w| &w.value)
        .find(|b| {
            b.after_cipher
                && b.pre.is_none()
                && b.op == super::space::Op::Xor
                && !b.key.is_empty()
                && !b.start.from_end
        })
        .cloned()
}

fn undo_xor(file: &[u8], x: &super::hints::BytewiseLayer) -> Zeroizing<Vec<u8>> {
    let mut out = Zeroizing::new(file.to_vec());
    if let Some(rest) = out.get_mut(x.start.at..) {
        rest.iter_mut()
            .zip(x.key.iter().cycle())
            .for_each(|(b, k)| *b ^= k);
    }
    out
}

/// `found` (a recipe for the file with the xor undone) with the xor as its first layer, when it then opens `file`.
fn with_xor(
    mut found: Found,
    x: &super::hints::BytewiseLayer,
    file: &[u8],
    keys: &[Zeroizing<Vec<u8>>],
    reads: &(dyn Fn(&[u8]) -> Option<usize> + Sync),
) -> Option<Found> {
    use super::super::layers::{Layer, Ranges};
    use super::super::steps::Bytes;
    let hex: String = x.key.iter().map(|b| format!("{b:02x}")).collect();
    found.recipe.layers.insert(
        0,
        Layer::Partial {
            ranges: Ranges::From { pos: x.start },
            joined: false,
            layers: vec![Layer::Xor {
                with: Bytes::Hex { hex },
            }],
        },
    );
    found.recipe.check().ok()?;
    let raw = keys.get(found.key_file)?;
    let form = &found.recipe.roles.first()?.form;
    let read = studio_crypt::keytext::read(form, raw, 4096).ok()?;
    let roles = [(found.role.clone(), read)];
    let opened = found
        .recipe
        .decrypt(file, &super::super::doc::Context::new(&roles, "data.sah"))
        .ok()?;
    reads(&opened.plain)?;
    found.words = format!(
        "a repeating xor over the encrypted bytes from byte {} undone first; then {}",
        x.start.at, found.words
    );
    Some(found)
}

#[allow(clippy::too_many_arguments)]
fn search_in(
    space: &Space,
    file: &[u8],
    keys: &[Zeroizing<Vec<u8>>],
    reads: &(dyn Fn(&[u8]) -> Option<usize> + Sync),
    options: &Options,
    started: Instant,
    hints: &Hints,
) -> Result<Outcome, String> {
    let readings = keys::readings(space, keys);
    let units: Vec<Unit> = keys::units(space, &readings, file, hints)
        .into_iter()
        .filter(|(tier, _)| options.deep || *tier <= QUICK_TIER)
        .map(|(_, u)| u)
        .collect();
    let items = order(space, &readings, &units, hints);
    // Each derivation is made once, when its first pass runs, and kept for its later passes (wiped when dropped).
    let derived: Vec<OnceLock<Option<Zeroizing<Vec<u8>>>>> =
        units.iter().map(|_| OnceLock::new()).collect();
    let meter = super::Meter::new(options.profile);
    let plan = Plan {
        deadline: Some(started + options.budget),
        ..plan(space, file, hints, options, Some(&meter))
    };
    let ctx = Ctx {
        space,
        readings: &readings,
        file,
        hints,
    };
    let fresh = Checkpoint::new(space, file, keys.len());
    let checkpoint = options.checkpoint.as_deref().filter(|_| options.deep);
    let (cp, warning) = match checkpoint.map(|p| deep::load(p, &fresh)) {
        Some(Ok(Some(cp))) => (cp, None),
        Some(Err(why)) => (fresh.clone(), Some(why)),
        _ => (fresh.clone(), None),
    };
    let resumed = cp.cursor > 0;
    let from = cp.cursor.min(items.len());
    let deadline = started + options.budget;
    let last = options
        .max_units
        .map_or(items.len(), |n| from.saturating_add(n).min(items.len()));
    let stopped = || options.cancel.load(Ordering::Relaxed) || Instant::now() >= deadline;
    let state = Mutex::new(State {
        done: vec![false; items.len() - from],
        cp,
        found: None,
        last_save: Instant::now(),
        since_save: 0,
    });
    let next = AtomicUsize::new(from);
    let found_at = AtomicUsize::new(usize::MAX);
    let threads = match options.threads {
        0 => std::thread::available_parallelism().map_or(4, |n| n.get()),
        n => n,
    }
    .clamp(1, 64);
    let work = || {
        loop {
            if stopped() {
                return;
            }
            let i = next.fetch_add(1, Ordering::Relaxed);
            if i >= last || i > found_at.load(Ordering::Relaxed) {
                return;
            }
            let stop = || stopped() || found_at.load(Ordering::Relaxed) < i;
            let (u, pass) = items[i];
            let (found, near, hits, whole) =
                unit(&ctx, &plan, &units[u], &derived[u], pass, reads, &stop);
            let mut s = state
                .lock()
                .unwrap_or_else(std::sync::PoisonError::into_inner);
            s.cp.hits += hits;
            s.cp.near.extend(near);
            if s.cp.near.len() > 4 * SHORTLIST {
                rank(&mut s.cp.near);
            }
            if let Some(f) = found {
                found_at.fetch_min(i, Ordering::Relaxed);
                if s.found.as_ref().is_none_or(|(j, _)| i < *j) {
                    s.found = Some((i, f));
                }
            }
            if whole {
                s.done[i - from] = true;
                let mut c = s.cp.cursor.max(from);
                while c < items.len() && s.done[c - from] {
                    c += 1;
                }
                s.cp.cursor = c;
            }
            s.since_save += 1;
            if let Some(p) = checkpoint
                && (s.last_save.elapsed() >= SAVE_EVERY || s.since_save >= SAVE_EVERY_UNITS)
            {
                // A place that cannot be saved costs a resume only: the search goes on.
                let _ = deep::save(p, &s.cp);
                s.last_save = Instant::now();
                s.since_save = 0;
            }
        }
    };
    std::thread::scope(|scope| {
        for _ in 0..threads {
            scope.spawn(work);
        }
    });
    let mut s = state
        .into_inner()
        .unwrap_or_else(std::sync::PoisonError::into_inner);
    rank(&mut s.cp.near);
    if let Some(p) = checkpoint {
        deep::save(p, &s.cp)?;
    }
    drop(plan);
    let profile = meter.costs();
    let found = s.found.map(|(_, f)| f);
    let complete = found.is_some() || s.cp.cursor >= items.len();
    Ok(Outcome {
        stats: Stats {
            units_tried: s.cp.cursor,
            units_total: items.len(),
            hits: s.cp.hits,
            millis: started.elapsed().as_millis() as u64,
            complete,
            cancelled: options.cancel.load(Ordering::Relaxed),
            resumed,
            warning,
            profile,
        },
        shortlist: if found.is_some() {
            Vec::new()
        } else {
            s.cp.near
        },
        found,
    })
}

/// One unit of work: a derivation's key material (made once, in `cache`), scanned with the modes of pass `pass`, and
/// each hit opened. Returns what it found, its near misses, how many hits, and whether it ran whole (not cut off by a
/// stop).
#[allow(clippy::too_many_arguments)]
fn unit(
    ctx: &Ctx,
    plan: &Plan,
    u: &Unit,
    cache: &OnceLock<Option<Zeroizing<Vec<u8>>>>,
    pass: u8,
    reads: &(dyn Fn(&[u8]) -> Option<usize> + Sync),
    stop: &dyn Fn() -> bool,
) -> (Option<Found>, Vec<NearMiss>, usize, bool) {
    let meter = plan.meter;
    let t = meter.and_then(|m| m.start());
    let derived = cache
        .get_or_init(|| keys::derive(ctx.space, ctx.readings, u, ctx.file, ctx.hints, plan.cancel))
        .as_ref();
    if let Some(m) = meter {
        m.add(
            || {
                format!(
                    "derive {:?}",
                    ctx.space.key_steps.get(u.step).map(|s| s.kind)
                )
            },
            t,
        );
    }
    let Some(bytes) = derived else {
        // A cancelled derivation is not cached as done: its unit did not run whole.
        return (None, Vec::new(), 0, !stop());
    };
    let Some(reading) = ctx.readings.get(u.reading) else {
        return (None, Vec::new(), 0, true);
    };
    let asis = ctx
        .space
        .key_steps
        .get(u.step)
        .is_some_and(|s| s.kind == StepKind::Asis);
    let m = Material {
        unit: *u,
        bytes,
        tail: reading.tail.as_ref().map(|t| t.as_slice()),
        exact: asis || u.out > 0,
        iv_after: u.out > 0,
    };
    let t = meter.and_then(|m| m.start());
    let mut hits: Vec<Hit> = plan.scan(&m, pass);
    if let Some(m) = meter {
        m.add(|| "scan (all)".into(), t);
    }
    let interrupted = stop();
    let mut seen = Vec::new();
    hits.retain(|h| {
        let key = (h.cipher, h.key_len, h.mode, h.d, h.iv, h.step, h.tag_at);
        !seen.contains(&key) && {
            seen.push(key);
            true
        }
    });
    let count = hits.len();
    hits.truncate(MAX_HITS);
    let mut near = Vec::new();
    for hit in &hits {
        if stop() {
            return (None, near, count, false);
        }
        let t = meter.and_then(|m| m.start());
        let solved = solve::solve(ctx, hit, bytes, reads, stop);
        if let Some(m) = meter {
            m.add(|| "solve".into(), t);
        }
        match solved {
            Ok(f) => return (Some(f), near, count, true),
            Err(n) => near.push(*n),
        }
    }
    (None, near, count, !interrupted && !stop())
}

/// The work, in the order it is done: each (unit, pass), likeliest per cost first. A unit's likelihood is its key file's
/// reading's (the likeliest reading first) shared by every salt span and round count of its derivation (a hinted salt
/// place weighs more); a pass's is its share of the space's modes; its cost is the derivation's and the pass's scan.
/// Ties keep the units' own order (cheap tiers first).
fn order(
    space: &Space,
    readings: &[keys::Reading],
    units: &[Unit],
    hints: &Hints,
) -> Vec<(usize, u8)> {
    // Units a hint chose (a client's label or round count) share their likelihood apart from the space's own.
    let mut siblings: std::collections::HashMap<(usize, usize, bool), f64> = Default::default();
    for u in units {
        *siblings
            .entry((u.reading, u.step, u.hinted(space, hints)))
            .or_default() += 1.0;
    }
    let passes = space.passes();
    let modes_in = |p: u8| {
        space
            .modes
            .iter()
            .filter(|m| m.pass == p)
            .map(|m| ModeId::of(m).len().max(1))
            .sum::<usize>() as f64
    };
    let all_modes: f64 = (0..passes).map(modes_in).sum::<f64>().max(1.0);
    let mut items: Vec<(f64, usize, u8)> = Vec::with_capacity(units.len() * usize::from(passes));
    for (i, u) in units.iter().enumerate() {
        let Some(spec) = space.key_steps.get(u.step) else {
            continue;
        };
        let primary = readings.get(u.reading).is_some_and(|r| r.primary);
        let hinted_salt = u
            .salt
            .is_some_and(|(at, _)| hints.salt_offsets.iter().any(|w| w.value == at));
        let chosen = u.hinted(space, hints);
        let prior = if primary { 1.0 } else { 0.5 }
            * if hinted_salt { 64.0 } else { 1.0 }
            * if chosen { 16.0 } else { 1.0 }
            / siblings
                .get(&(u.reading, u.step, chosen))
                .copied()
                .unwrap_or(1.0);
        let derive = keys::cost_us(spec, u.rounds) as f64;
        for p in 0..passes {
            let score = prior * modes_in(p) / all_modes / (derive + space.pass_cost(p) as f64);
            items.push((score, i, p));
        }
    }
    // Stable: equal scores keep the units' order, then the passes'.
    items.sort_by(|a, b| b.0.total_cmp(&a.0));
    items.into_iter().map(|(_, i, p)| (i, p)).collect()
}

/// The near misses, nearest first, each layout once, the shortlist's length at most.
fn rank(near: &mut Vec<NearMiss>) {
    near.sort_by(|a, b| b.score.total_cmp(&a.score));
    let mut seen = std::collections::HashSet::new();
    near.retain(|n| seen.insert(n.words.clone()));
    near.truncate(SHORTLIST);
}
