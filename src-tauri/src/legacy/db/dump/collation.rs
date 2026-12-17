//! The rules SQL Server compares a column's letters by, read into words of the studio's own and written from those: a
//! name of rules cannot be quoted in a statement, so no letter of one that was read goes into it.

/// The languages, the longer name first where one begins another.
const LANGUAGES: &[&str] = &[
    "SQL_Latin1_General_CP1250",
    "SQL_Latin1_General_CP1251",
    "SQL_Latin1_General_CP1253",
    "SQL_Latin1_General_CP1254",
    "SQL_Latin1_General_CP1255",
    "SQL_Latin1_General_CP1256",
    "SQL_Latin1_General_CP1257",
    "SQL_Latin1_General_CP437",
    "SQL_Latin1_General_CP850",
    "SQL_Latin1_General_CP1",
    "Latin1_General",
    "Korean_Wansung",
    "Korean",
    "Chinese_PRC_Stroke",
    "Chinese_PRC",
    "Chinese_Simplified_Pinyin",
    "Chinese_Simplified_Stroke_Order",
    "Chinese_Taiwan_Bopomofo",
    "Chinese_Taiwan_Stroke",
    "Chinese_Traditional_Pinyin",
    "Chinese_Traditional_Stroke_Order",
    "Chinese_Hong_Kong_Stroke",
    "Japanese_Unicode",
    "Japanese_XJIS",
    "Japanese",
    "Cyrillic_General",
    "Ukrainian",
    "Thai",
    "Vietnamese",
    "Turkish",
    "Arabic",
    "Hebrew",
    "Greek",
    "French",
    "German_PhoneBook",
    "Modern_Spanish",
    "Traditional_Spanish",
    "Polish",
    "Czech",
    "Hungarian",
    "Romanian",
    "Danish_Norwegian",
    "Finnish_Swedish",
];

/// What may follow a language: its version, and which letters are the same.
const RULES: &[&str] = &[
    "90", "100", "140", "160", "BIN", "BIN2", "CI", "CS", "AI", "AS", "KS", "WS", "SC", "UTF8",
];

/// The rules `said` names, in the studio's own words; `None`: the studio does not know them.
pub(super) fn known(said: &str) -> Option<String> {
    let (language, rest) = (LANGUAGES.iter()).find_map(|l| Some((*l, said.strip_prefix(*l)?)))?;
    let mut words = vec![language];
    if !rest.is_empty() {
        for rule in rest.strip_prefix('_')?.split('_') {
            words.push(RULES.iter().find(|r| **r == rule)?);
        }
    }
    Some(words.join("_"))
}

#[cfg(test)]
mod tests {
    use super::known;

    #[test]
    fn rules_are_written_in_the_studios_own_words() {
        for same in [
            "Korean_Wansung_CI_AS",
            "Korean_Wansung_100_CI_AS_KS_WS_SC",
            "SQL_Latin1_General_CP1_CI_AS",
            "Latin1_General_100_CI_AS_SC_UTF8",
            "Chinese_PRC_BIN2",
        ] {
            assert_eq!(known(same).as_deref(), Some(same));
        }
        for other in [
            "",
            "x",
            "Korean_Wansung_CI_AS DEFAULT 1",
            "Korean_Wansung_",
            "database_default",
        ] {
            assert_eq!(known(other), None, "{other}");
        }
    }
}
