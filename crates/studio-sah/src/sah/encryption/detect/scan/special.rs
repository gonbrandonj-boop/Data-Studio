//! The modes whose first block is not a plain function of the key and an IV: SIV, GCM-SIV and the stream ciphers.

use super::*;

impl Scan<'_, '_, '_, '_> {
    /// SIV: its CTR key the derivation's second half, its IV the tag, just before the data or near the end.
    pub(super) fn siv(&mut self, spec: &BlockSpec, mode: ModeId, nl: usize) {
        let Some(k2) = self.key(self.kl, self.kl) else {
            return;
        };
        let Ok(b) = new_search_block(spec, k2) else {
            return;
        };
        let f = self.plan.file;
        let allowed = self.plan.allowed.clone();
        if matches!(mode, ModeId::Siv(TagAt::First)) {
            for &d in &self.plan.starts.clone() {
                let (Some(v), Some(data)) =
                    (d.checked_sub(16).and_then(|a| f.get(a..d)), f.get(d..))
                else {
                    continue;
                };
                let Some(plain) = modes::prefix(mode, b.as_ref(), v, None, data, probe::QUICK)
                else {
                    continue;
                };
                let more = || modes::prefix(mode, b.as_ref(), v, None, data, probe::CONFIRM);
                if let Some(s) = self.test(&plain, &allowed, more) {
                    self.push(
                        Found {
                            mode,
                            nl,
                            iv: IvSrc::None,
                            step: None,
                            tag_at: Some(d - 16),
                        },
                        d,
                        s,
                    );
                }
            }
            return;
        }
        // The tag near the end: one keystream for every start.
        for at in self
            .plan
            .ends
            .iter()
            .filter_map(|&x| f.len().checked_sub(x))
            .collect::<Vec<_>>()
        {
            let Some(v) = f.get(at..at + 16) else {
                continue;
            };
            let Some(ks) =
                modes::prefix(mode, b.as_ref(), v, None, &[0; probe::QUICK], probe::QUICK)
            else {
                continue;
            };
            let what = Found {
                mode,
                nl,
                iv: IvSrc::None,
                step: None,
                tag_at: Some(at),
            };
            let more =
                |d: usize| modes::prefix(mode, b.as_ref(), v, None, f.get(d..)?, probe::CONFIRM);
            self.sweep(&ks, true, what, &more);
        }
    }

    /// GCM-SIV: its encryption key from the nonce, its counter from the tag: after the data (with a nonce at the end:
    /// right after it), or after a first chunk.
    pub(super) fn gcm_siv(&mut self, spec: &BlockSpec, kg: &dyn Block, nl: usize) {
        let f = self.plan.file;
        let n = f.len();
        let tags: Vec<usize> = self
            .plan
            .ends
            .iter()
            .filter_map(|&x| n.checked_sub(x))
            .collect();
        // (nonce source, nonce, the tags to try: `None` for the ends and each start's chunk tags).
        let mut nonces: Vec<(IvSrc, Vec<u8>, Option<Vec<usize>>)> = self
            .fixed_ivs(nl, self.kl)
            .into_iter()
            .map(|(s, v)| (s, v, None))
            .collect();
        for (s, v) in self.end_ivs(nl) {
            if let IvSrc::At { at } = s {
                nonces.push((s, v, Some(vec![at + nl])));
            }
        }
        for (src, nonce, only) in nonces {
            let Some(enc) = modes::gcm_siv_key(kg, &nonce, self.kl) else {
                continue;
            };
            let Ok(e) = new_search_block(spec, &enc) else {
                continue;
            };
            for &at in only.as_ref().unwrap_or(&tags) {
                let Some(tag) = f.get(at..at + 16) else {
                    continue;
                };
                let Some(ks) = modes::prefix(
                    ModeId::GcmSiv,
                    e.as_ref(),
                    &nonce,
                    Some(tag),
                    &[0; probe::QUICK],
                    probe::QUICK,
                ) else {
                    continue;
                };
                let what = Found {
                    mode: ModeId::GcmSiv,
                    nl,
                    iv: src,
                    step: None,
                    tag_at: Some(at),
                };
                let more = |d: usize| {
                    modes::prefix(
                        ModeId::GcmSiv,
                        e.as_ref(),
                        &nonce,
                        Some(tag),
                        f.get(d..)?,
                        probe::CONFIRM,
                    )
                };
                self.sweep(&ks, true, what, &more);
            }
            // A first chunk's tag right after it, for the fixed nonces: per start (a deep search only).
            if !self.plan.deep || only.is_some() {
                continue;
            }
            for &d in &self.plan.starts.clone() {
                for &size in &self.plan.space.chunks.sizes.clone() {
                    for at in [d + size, d + size - 16.min(size)] {
                        let (Some(tag), Some(c)) = (f.get(at..at + 16), f.get(d..d + probe::QUICK))
                        else {
                            continue;
                        };
                        let Some(ks) = modes::prefix(
                            ModeId::GcmSiv,
                            e.as_ref(),
                            &nonce,
                            Some(tag),
                            &[0; probe::QUICK],
                            probe::QUICK,
                        ) else {
                            continue;
                        };
                        let mut plain = [0u8; probe::QUICK];
                        plain
                            .iter_mut()
                            .zip(c.iter().zip(&ks))
                            .for_each(|(p, (a, b))| *p = a ^ b);
                        let more = || {
                            modes::prefix(
                                ModeId::GcmSiv,
                                e.as_ref(),
                                &nonce,
                                Some(tag),
                                f.get(d..)?,
                                probe::CONFIRM,
                            )
                        };
                        let allowed = self.plan.allowed.clone();
                        if let Some(s) = self.test(&plain, &allowed, more) {
                            self.push(
                                Found {
                                    mode: ModeId::GcmSiv,
                                    nl,
                                    iv: src,
                                    step: None,
                                    tag_at: Some(at),
                                },
                                d,
                                s,
                            );
                        }
                    }
                }
            }
        }
        // The nonce right before the data, the tag after it or after its first chunk (a deep search only).
        if !self.plan.deep || !self.plan.src(NonceSource::AfterHeader) {
            return;
        }
        for &d in &self.plan.starts.clone() {
            let Some(nonce) = d.checked_sub(nl).and_then(|a| f.get(a..d)) else {
                continue;
            };
            let Some(enc) = modes::gcm_siv_key(kg, nonce, self.kl) else {
                continue;
            };
            let Ok(e) = new_search_block(spec, &enc) else {
                continue;
            };
            let mut ats: Vec<usize> = tags.clone();
            for &size in &self.plan.space.chunks.sizes {
                ats.extend([d + size, d + size - 16.min(size)]);
            }
            for at in ats {
                let (Some(tag), Some(c)) = (f.get(at..at + 16), f.get(d..d + probe::QUICK)) else {
                    continue;
                };
                let Some(ks) = modes::prefix(
                    ModeId::GcmSiv,
                    e.as_ref(),
                    nonce,
                    Some(tag),
                    &[0; probe::QUICK],
                    probe::QUICK,
                ) else {
                    continue;
                };
                let mut plain = [0u8; probe::QUICK];
                plain
                    .iter_mut()
                    .zip(c.iter().zip(&ks))
                    .for_each(|(p, (a, b))| *p = a ^ b);
                let more = || {
                    modes::prefix(
                        ModeId::GcmSiv,
                        e.as_ref(),
                        nonce,
                        Some(tag),
                        f.get(d..)?,
                        probe::CONFIRM,
                    )
                };
                let allowed = self.plan.allowed.clone();
                if let Some(s) = self.test(&plain, &allowed, more) {
                    self.push(
                        Found {
                            mode: ModeId::GcmSiv,
                            nl,
                            iv: IvSrc::At { at: d - nl },
                            step: None,
                            tag_at: Some(at),
                        },
                        d,
                        s,
                    );
                }
            }
        }
    }

    pub(super) fn stream(&mut self, id: StreamId) {
        let Some(key) = self.key(0, self.kl) else {
            return;
        };
        let key = key.to_vec();
        let f = self.plan.file;
        for &(mode, mspec) in &self.plan.modes.clone() {
            if !mode.on_stream()
                || mspec.pass != self.pass
                || (mode == ModeId::Poly1305 && matches!(id, StreamId::Rc4 | StreamId::Salsa20))
            {
                continue;
            }
            let aead = mode == ModeId::Poly1305;
            for nl in mode.nonce_lens(mspec, 64, Some(id)) {
                let mut fixed: Vec<(IvSrc, Vec<u8>, bool)> = self
                    .fixed_ivs(nl, self.kl)
                    .into_iter()
                    .map(|(s, v)| (s, v, false))
                    .collect();
                fixed.extend(self.end_ivs(nl).into_iter().map(|(s, v)| (s, v, true)));
                for (src, base, at_end) in fixed {
                    for &step in &self.steps_for(mode, at_end).to_vec() {
                        let nonce = match step {
                            Some(s) if nl >= 8 => match s.apply(&base) {
                                Some(v) => v,
                                None => continue,
                            },
                            Some(_) => continue,
                            None => base.clone(),
                        };
                        let Some(ks) = modes::stream_prefix(
                            id,
                            aead,
                            &key,
                            &nonce,
                            &[0; probe::QUICK],
                            probe::QUICK,
                        ) else {
                            continue;
                        };
                        let what = Found {
                            mode,
                            nl,
                            iv: src,
                            step,
                            tag_at: None,
                        };
                        let more = |d: usize| {
                            modes::stream_prefix(
                                id,
                                aead,
                                &key,
                                &nonce,
                                f.get(d..)?,
                                probe::CONFIRM,
                            )
                        };
                        self.sweep(&ks, at_end, what, &more);
                    }
                }
                if nl == 0 || !self.plan.src(NonceSource::AfterHeader) {
                    continue;
                }
                for &d in &self.plan.starts.clone() {
                    let Some(nonce) = d.checked_sub(nl).and_then(|a| f.get(a..d)) else {
                        continue;
                    };
                    let Some(plain) =
                        modes::stream_prefix(id, aead, &key, nonce, &f[d..], probe::QUICK)
                    else {
                        continue;
                    };
                    let more =
                        || modes::stream_prefix(id, aead, &key, nonce, f.get(d..)?, probe::CONFIRM);
                    let allowed = self.plan.allowed.clone();
                    if let Some(s) = self.test(&plain, &allowed, more) {
                        self.push(
                            Found {
                                mode,
                                nl,
                                iv: IvSrc::At { at: d - nl },
                                step: None,
                                tag_at: None,
                            },
                            d,
                            s,
                        );
                    }
                }
            }
        }
    }
}
