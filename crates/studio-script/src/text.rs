//! Messages that come from a script (its `fail`, its errors) before they reach the user.

use std::fmt::{self, Display, Write};

/// Characters kept of a script's message.
pub(crate) const MAX_MESSAGE: usize = 200;
/// What the user sees instead of a script's own words when the run was given key bytes.
pub(crate) const WITHHELD: &str = "the script reported a failure";

/// A message the script wrote or chose, safe to show. When the run holds any key bytes the script could have
/// encoded them in any way (decimal, base64, its length, a number), so none of its text is shown: only
/// [`WITHHELD`]. Without keys it is cut to [`MAX_MESSAGE`] characters first, then its control characters are
/// blanked, in one pass.
pub(crate) fn sanitize<'k>(msg: &str, mut keys: impl Iterator<Item = &'k [u8]>) -> String {
    if keys.any(|k| !k.is_empty()) {
        return WITHHELD.into();
    }
    msg.chars()
        .take(MAX_MESSAGE)
        .map(|c| if c.is_control() { ' ' } else { c })
        .collect()
}

/// `v` formatted, but never past [`MAX_MESSAGE`] characters: a thrown 100k-element array is not printed whole.
pub(crate) fn bounded(v: &impl Display) -> String {
    struct Cut(String, usize);
    impl Write for Cut {
        fn write_str(&mut self, s: &str) -> fmt::Result {
            for c in s.chars() {
                if self.1 == 0 {
                    return Err(fmt::Error);
                }
                self.0.push(c);
                self.1 -= 1;
            }
            Ok(())
        }
    }
    let mut out = Cut(String::new(), MAX_MESSAGE);
    // An error only means the cut was reached.
    let _ = write!(out, "{v}");
    out.0
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_message_is_cut_and_blanked_without_keys() {
        assert_eq!(sanitize("bad\nthing", std::iter::empty()), "bad thing");
        assert_eq!(
            sanitize(&"é".repeat(500), std::iter::empty())
                .chars()
                .count(),
            MAX_MESSAGE
        );
        // An empty key holds no bytes.
        assert_eq!(sanitize("fine", [&b""[..]].into_iter()), "fine");
    }

    #[test]
    fn any_key_withholds_the_whole_message() {
        for key in [&b"\x01"[..], b"\x11\x22\x33", &[7u8; 4096]] {
            assert_eq!(sanitize("anything at all", [key].into_iter()), WITHHELD);
        }
    }

    #[test]
    fn a_16_mib_message_against_a_4_kib_key_returns_at_once() {
        let msg = "y".repeat(16 << 20);
        let key = vec![b'y'; 4096];
        let start = std::time::Instant::now();
        assert_eq!(sanitize(&msg, [&key[..]].into_iter()), WITHHELD);
        assert_eq!(sanitize(&msg, std::iter::empty()).len(), MAX_MESSAGE);
        assert!(start.elapsed() < std::time::Duration::from_secs(1));
    }

    #[test]
    fn formatting_stops_at_the_cap() {
        let long: Vec<u32> = (0..1_000_000).collect();
        assert_eq!(
            bounded(&format_args!("{long:?}")).chars().count(),
            MAX_MESSAGE
        );
        assert_eq!(bounded(&"short"), "short");
    }
}
