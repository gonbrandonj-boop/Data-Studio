//! Partial layers: ranges of the file through their inner layers, each on its own or joined.

use super::*;

/// A partial layer read (`kept` none) or written back: each range through the inner layers.
#[allow(clippy::too_many_arguments)]
pub(super) fn partial(
    ranges: &Ranges,
    joined: bool,
    layers: &[Layer],
    data: &[u8],
    run: &Run,
    at: &str,
    kept: Option<&[Vec<Kept>]>,
) -> Result<(Data, Vec<Vec<Kept>>), String> {
    let list = ranges.resolve(data.len())?;
    // Its bytes, for the keys its layers read from them, while its ranges run.
    run.outer
        .borrow_mut()
        .push((Zeroizing::new(data.to_vec()), list.clone()));
    let out = partial_runs(ranges, joined, layers, data, run, at, kept, list);
    run.outer.borrow_mut().pop();
    out
}

/// A partial layer's ranges, `list`, each run.
#[allow(clippy::too_many_arguments)]
pub(super) fn partial_runs(
    ranges: &Ranges,
    joined: bool,
    layers: &[Layer],
    data: &[u8],
    run: &Run,
    at: &str,
    kept: Option<&[Vec<Kept>]>,
    list: Vec<std::ops::Range<usize>>,
) -> Result<(Data, Vec<Vec<Kept>>), String> {
    let inner = format!("{at}.");
    let through = |bytes: Data, k: usize| -> Result<(Data, Vec<Kept>), String> {
        run.runs.set(run.runs.get() + 1);
        if run.runs.get() > MAX_ALL_RUNS {
            return Err(format!(
                "partial layers run at most {MAX_ALL_RUNS} ranges in all, however nested"
            ));
        }
        run.partial.set(run.partial.get() + 1);
        let out = match kept {
            None => open(layers, bytes, run, &inner),
            Some(runs) => {
                let ks = runs.get(k).map_or(&[][..], Vec::as_slice);
                seal(layers, bytes, run, ks, &inner).map(|b| (b, Vec::new()))
            }
        };
        run.partial.set(run.partial.get() - 1);
        out
    };
    let sealing = kept.is_some();
    if let Ranges::From { .. } = ranges {
        let r = list.first().cloned().unwrap_or(data.len()..data.len());
        let (mid, k) = through(Zeroizing::new(data[r.clone()].to_vec()), 0)?;
        if r.start.saturating_add(mid.len()) > MAX_OUTPUT {
            return Err(format!("it opens to more than {MAX_OUTPUT} bytes"));
        }
        let mut out = Zeroizing::new(data[..r.start].to_vec());
        out.extend_from_slice(&mid);
        return Ok((out, vec![k]));
    }
    if joined {
        let bytes: Vec<u8> = list
            .iter()
            .flat_map(|r| data[r.clone()].iter().copied())
            .collect();
        let (mid, k) = through(Zeroizing::new(bytes), 0)?;
        let taken: usize = list.iter().map(|r| r.len()).sum();
        if mid.len() != taken {
            changed(sealing, data.len() - taken + mid.len())?;
            // Its length changed: what it opened in the first range's place, the others gone (read only).
            let mut mids = vec![Zeroizing::new(Vec::new()); list.len()];
            if let Some(first) = mids.first_mut() {
                *first = mid;
            }
            return Ok((splice(data, &list, &mids), vec![k]));
        }
        let mut out = Zeroizing::new(data.to_vec());
        let mut from = 0;
        for r in &list {
            out[r.clone()].copy_from_slice(&mid[from..from + r.len()]);
            from += r.len();
        }
        return Ok((out, vec![k]));
    }
    if list.len() > MAX_RUNS {
        return Err(format!(
            "a partial layer runs at most {MAX_RUNS} ranges apart (join them)"
        ));
    }
    let mut runs = Vec::with_capacity(list.len());
    let mut mids = Vec::with_capacity(list.len());
    // What the output would hold so far: the bytes outside the ranges, and each range as it came out.
    let mut total = data.len() - list.iter().map(|r| r.len()).sum::<usize>();
    for (k, r) in list.iter().enumerate() {
        let (mid, kk) = through(Zeroizing::new(data[r.clone()].to_vec()), k)?;
        total = total.saturating_add(mid.len());
        if mid.len() != r.len() {
            changed(sealing, total)?;
        }
        mids.push(mid);
        runs.push(kk);
    }
    if mids.iter().zip(&list).all(|(m, r)| m.len() == r.len()) {
        let mut out = Zeroizing::new(data.to_vec());
        for (m, r) in mids.iter().zip(&list) {
            out[r.clone()].copy_from_slice(m);
        }
        return Ok((out, runs));
    }
    // A layer changed a range's length: the bytes between ranges kept, each range's opened bytes in its place. Such
    // a file opens read only ([`Layer::read_only_reason`]): its ranges could not be found again.
    Ok((splice(data, &list, &mids), runs))
}

/// A range's length changed, the output `total` bytes so far: refused when written back (its ranges would not be
/// found again) or past [`MAX_OUTPUT`] (each range may be small and still open to many bytes).
fn changed(sealing: bool, total: usize) -> Result<(), String> {
    if sealing {
        return Err(
            "its inner layers change the length of a range, so it is not written back".into(),
        );
    }
    if total > MAX_OUTPUT {
        return Err(format!(
            "its ranges open to more than {MAX_OUTPUT} bytes in all"
        ));
    }
    Ok(())
}

/// `data` with each of `ranges` (apart, in any order) replaced by its `mids`.
fn splice(data: &[u8], ranges: &[std::ops::Range<usize>], mids: &[Data]) -> Data {
    let mut order: Vec<usize> = (0..ranges.len()).collect();
    order.sort_by_key(|&i| ranges[i].start);
    let mut out = Zeroizing::new(Vec::with_capacity(data.len()));
    let mut at = 0;
    for i in order {
        let r = &ranges[i];
        out.extend_from_slice(&data[at.min(r.start)..r.start]);
        out.extend_from_slice(&mids[i]);
        at = at.max(r.end);
    }
    out.extend_from_slice(&data[at.min(data.len())..]);
    out
}
