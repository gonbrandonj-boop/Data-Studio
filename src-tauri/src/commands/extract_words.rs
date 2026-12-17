//! An extraction's words (moved out of `archive.rs`, which is over 800 lines): what was written, skipped, failed, and
//! an old client's earlier copies left out (review N2).

use studio_formats::archive::extract::ExtractReport;

/// What an extraction did, in words.
pub(crate) fn extract_message(report: &ExtractReport) -> String {
    let failed = report
        .first_failure
        .as_ref()
        .map_or_else(String::new, |why| {
            format!(", {} failed (the first: {why})", report.failed)
        });
    // Review N2: an old client's earlier copy of a path held twice is never written.
    let shadowed = if report.shadowed > 0 {
        format!(
            ", {} left out: not read by the game, which reads a later copy of the same path",
            report.shadowed
        )
    } else {
        String::new()
    };
    format!(
        "{} written ({:.1} MiB), {} skipped (already there){failed}{shadowed}{}",
        report.written,
        report.bytes as f64 / 1_048_576.0,
        report.skipped_existing,
        if report.cancelled { ", cancelled" } else { "" }
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Review N2: an old client's earlier copy of a path held twice is left out of an extraction, and the words say so.
    #[test]
    fn an_extraction_names_the_copies_the_game_does_not_read() {
        let report = ExtractReport {
            written: 1,
            shadowed: 2,
            ..ExtractReport::default()
        };
        assert_eq!(
            extract_message(&report),
            "1 written (0.0 MiB), 0 skipped (already there), 2 left out: not read by the game, which reads a later copy of the same path"
        );
        let shadowed = ExtractReport {
            shadowed: 1,
            ..ExtractReport::default()
        };
        assert!(extract_message(&shadowed).ends_with(
            "1 left out: not read by the game, which reads a later copy of the same path"
        ));
        assert_eq!(
            extract_message(&ExtractReport::default()),
            "0 written (0.0 MiB), 0 skipped (already there)"
        );
    }
}
