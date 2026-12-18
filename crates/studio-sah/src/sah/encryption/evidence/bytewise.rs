//! A repeating bytewise key over structured plain bytes, found by statistics rather than alignment: the period from
//! how often bytes repeat at each distance, then each key byte as the most likely under a plain-byte distribution
//! (the reference's, or a built-in one). Works when the reference is only similar to the archive, or absent.
//!
//! Schemes tried: xor (`c = p ^ k`) and add (`c = p + k`; a sub by `k` is an add by `-k`), and xor after undoing a position xor
//! (`c ^ i`) or a chain (`c[i] ^ c[i-1]`); a zero key there is the position xor or chain alone. A running state or PRNG keystream has no short period and is not found
//! here.

use zeroize::Zeroizing;

/// Bytes analysed: enough per residue class at the longest period, bounded for speed.
const SAMPLE: usize = 256 * 1024;
pub(super) const MAX_PERIOD: usize = 64;
/// The most candidate periods solved.
const MAX_TRIED: usize = 8;
/// The least gain in log-likelihood per byte (nats) over reading the bytes as they are.
const MIN_GAIN: f64 = 0.35;

/// A repeating bytewise key found over a candidate, its phase from the candidate's first byte.
#[derive(Clone, PartialEq)]
pub struct Bytewise {
    /// `xor` or `add` (a sub is an add of the negated key).
    pub scheme: &'static str,
    /// Undone before the key: `none`, `position-xor` or `chain`.
    pub pre: &'static str,
    pub key: Zeroizing<Vec<u8>>,
    /// Log-likelihood gain per byte over the bytes as they are.
    pub gain: f64,
}

impl std::fmt::Debug for Bytewise {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Bytewise")
            .field("scheme", &self.scheme)
            .field("pre", &self.pre)
            .field("period", &self.key.len())
            .field("gain", &self.gain)
            .finish_non_exhaustive()
    }
}

/// Log probabilities of plain bytes: the reference's distribution (smoothed), blended with a built-in one that favours
/// zeros and printable text (index files are mostly names, small integers and zero padding).
pub fn prior(reference: &[u8]) -> [f64; 256] {
    let mut built_in = [0.3f64; 256];
    built_in[0] = 30.0;
    (0x20..0x7f).for_each(|b| built_in[b] = 2.0);
    (1..16).for_each(|b| built_in[b] = 1.5);
    let total: f64 = built_in.iter().sum();
    let mut counts = [0f64; 256];
    // Compressed or random reference bytes say nothing of the archive's plain bytes.
    let sample = &reference[..reference.len().min(4 * SAMPLE)];
    if super::entropy(sample) < 7.0 {
        sample.iter().for_each(|&b| counts[b as usize] += 1.0);
    }
    let n = counts.iter().sum::<f64>();
    let mut out = [0f64; 256];
    for b in 0..256 {
        let builtin_p = built_in[b] / total;
        let p = if n > 0.0 {
            0.8 * (counts[b] + 0.5) / (n + 128.0) + 0.2 * builtin_p
        } else {
            builtin_p
        };
        out[b] = p.ln();
    }
    out
}

fn undo(scheme: &str, c: u8, k: u8) -> u8 {
    match scheme {
        "add" => c.wrapping_sub(k),
        _ => c ^ k,
    }
}

/// Periods whose repeat rate stands well above the typical distance's, smallest first.
fn periods(s: &[u8]) -> Vec<usize> {
    if s.len() < 8 * MAX_PERIOD {
        return Vec::new();
    }
    let rates: Vec<f64> = (1..=MAX_PERIOD)
        .map(|p| {
            (0..s.len() - p).filter(|&i| s[i] == s[i + p]).count() as f64 / (s.len() - p) as f64
        })
        .collect();
    let mut sorted = rates.clone();
    sorted.sort_by(f64::total_cmp);
    let median = sorted[sorted.len() / 2];
    let best = sorted[sorted.len() - 1];
    if best < 0.02 || best < 2.5 * median.max(1.0 / 256.0) {
        return Vec::new();
    }
    (1..=MAX_PERIOD)
        .filter(|&p| rates[p - 1] >= 0.6 * best)
        .take(MAX_TRIED)
        .collect()
}

/// The most likely key of `period` under `scheme`, and the decoded bytes' mean log-likelihood.
fn solve(
    s: &[u8],
    period: usize,
    scheme: &'static str,
    logp: &[f64; 256],
) -> (Zeroizing<Vec<u8>>, f64) {
    let mut key = Zeroizing::new(vec![0u8; period]);
    let mut total = 0.0;
    for (j, slot) in key.iter_mut().enumerate() {
        let mut hist = [0u32; 256];
        s.iter()
            .skip(j)
            .step_by(period)
            .for_each(|&b| hist[b as usize] += 1);
        let mut best = (f64::NEG_INFINITY, 0u8);
        for k in 0..=255u8 {
            let score: f64 = (0..256)
                .filter(|&c| hist[c] > 0)
                .map(|c| f64::from(hist[c]) * logp[undo(scheme, c as u8, k) as usize])
                .sum();
            if score > best.0 {
                best = (score, k);
            }
        }
        *slot = best.1;
        total += best.0;
    }
    minimal_period(&mut key);
    (key, total / s.len().max(1) as f64)
}

/// A pattern found at a multiple of its true period is the same key repeated: keep one copy.
pub(super) fn minimal_period(key: &mut Zeroizing<Vec<u8>>) {
    let n = key.len();
    if let Some(d) = (1..n).find(|&d| n.is_multiple_of(d) && (d..n).all(|i| key[i] == key[i - d])) {
        key.truncate(d);
    }
}

/// Mean log-likelihood of `candidate` with a repeating xor `key` (phased at `offset`) removed.
pub(super) fn xor_score(candidate: &[u8], key: &[u8], offset: usize, logp: &[f64; 256]) -> f64 {
    let s = &candidate[..candidate.len().min(SAMPLE)];
    if key.is_empty() {
        return mean_logp(s, logp);
    }
    let phase = key.len() - offset % key.len();
    s.iter()
        .enumerate()
        .map(|(i, &c)| logp[(c ^ key[(i + phase) % key.len()]) as usize])
        .sum::<f64>()
        / s.len().max(1) as f64
}

fn mean_logp(s: &[u8], logp: &[f64; 256]) -> f64 {
    s.iter().map(|&b| logp[b as usize]).sum::<f64>() / s.len().max(1) as f64
}

/// Finds a repeating bytewise key over `candidate` (from its first byte), if one explains it far better than none.
pub fn solve_bytewise(candidate: &[u8], logp: &[f64; 256]) -> Option<Bytewise> {
    let raw = &candidate[..candidate.len().min(SAMPLE)];
    let mut best: Option<Bytewise> = None;
    // Gains are measured against reading the bytes as they are.
    let base = mean_logp(raw, logp);
    for pre in ["none", "position-xor", "chain"] {
        let s: Vec<u8> = match pre {
            "none" => raw.to_vec(),
            "position-xor" => raw.iter().enumerate().map(|(i, &b)| b ^ i as u8).collect(),
            _ => std::iter::once(raw.first().copied().unwrap_or(0))
                .chain(raw.windows(2).map(|w| w[1] ^ w[0]))
                .collect(),
        };
        let mut tried = periods(&s);
        tried.push(1);
        for &p in &tried {
            for scheme in ["xor", "add"] {
                // Add and sub do not commute with a position xor or chain undone first.
                if scheme != "xor" && pre != "none" {
                    continue;
                }
                let (key, score) = solve(&s, p, scheme, logp);
                // Each key byte costs its description (ln 256), so a multiple of the true period never wins.
                let gain = score - base - key.len() as f64 * 256f64.ln() / s.len() as f64;
                // A zero key with nothing undone is no key at all.
                if key.iter().all(|&k| k == 0) && pre == "none" {
                    continue;
                }
                if gain >= MIN_GAIN && best.as_ref().is_none_or(|b| gain > b.gain + 1e-9) {
                    best = Some(Bytewise {
                        scheme,
                        pre,
                        key,
                        gain,
                    });
                }
            }
        }
    }
    best
}
