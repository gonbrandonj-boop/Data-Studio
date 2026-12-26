//! What is proven of each kind of file, and by which test: the lines of `evidence.txt` as [`Proof`]s, and the two
//! tables the documents hold of them. A proof here is a test of the studio's own code. None of them is the game
//! taking a file: that is checked by hand, and `docs/GAME_CHECKS.md` lists it.

use crate::registry::{self, SupportLevel};

const LINES: &str = include_str!("evidence.txt");

/// Kinds a proof may name that no client holds: model files of other programs, brought in and sent out.
const FROM_OTHER_PROGRAMS: &[&str] = &["glb", "fbx", "obj"];

/// What is done with a file.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub enum Operation {
    Read,
    Roundtrip,
    Edit,
    Create,
    Convert,
    Stage,
    Export,
    Reopen,
    Refuse,
    Codepage,
}

impl Operation {
    pub const ALL: [Operation; 10] = [
        Operation::Read,
        Operation::Roundtrip,
        Operation::Edit,
        Operation::Create,
        Operation::Convert,
        Operation::Stage,
        Operation::Export,
        Operation::Reopen,
        Operation::Refuse,
        Operation::Codepage,
    ];

    /// The word `evidence.txt` uses.
    pub const fn word(self) -> &'static str {
        match self {
            Operation::Read => "read",
            Operation::Roundtrip => "roundtrip",
            Operation::Edit => "edit",
            Operation::Create => "create",
            Operation::Convert => "convert",
            Operation::Stage => "stage",
            Operation::Export => "export",
            Operation::Reopen => "reopen",
            Operation::Refuse => "refuse",
            Operation::Codepage => "codepage",
        }
    }

    /// What the documents call it.
    pub const fn heading(self) -> &'static str {
        match self {
            Operation::Read => "Read",
            Operation::Roundtrip => "Saved unchanged",
            Operation::Edit => "Edited",
            Operation::Create => "Made new",
            Operation::Convert => "Converted",
            Operation::Stage => "Into a client",
            Operation::Export => "Out to a file",
            Operation::Reopen => "Read again",
            Operation::Refuse => "Refused when unsafe",
            Operation::Codepage => "Code page",
        }
    }

    fn parse(word: &str) -> Option<Operation> {
        Operation::ALL.into_iter().find(|o| o.word() == word)
    }
}

/// The episode profiles a proof may be of, as `evidence.txt` spells them, and what the documents call them. The
/// built-in profiles' ids are `studio_tables::sdata::profiles`'s own. Episode 4.5 has no reader of its own and no
/// built-in profile: it has a row so that the table says so, and a proof of Episode 4 or 5 is not counted for it.
pub const PROFILES: [(&str, &str); 6] = [
    ("ep4", "Episode 4"),
    ("ep4.5", "Episode 4.5"),
    ("ep5", "Episode 5"),
    ("ep6", "Episode 6"),
    ("ep8", "Episode 8"),
    ("custom", "A profile of your own"),
];

/// How a text is held, where a proof is of one way alone.
pub const TEXTS: [(&str, &str); 4] = [
    ("cp949", "Code page 949"),
    ("cp1252", "Code page 1252"),
    ("utf16", "UTF-16"),
    ("languages", "Episode 8's other languages kept in step"),
];

/// What a proof stands on.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Level {
    /// A file the test makes: it runs on every run.
    Fixture,
    /// Files of a real client: it runs only where this variable names them.
    Real(&'static str),
}

/// One test, and what it proves of which files.
#[derive(Debug, Clone)]
pub struct Proof {
    /// Extensions, lower case, as the registry spells them.
    pub kinds: Vec<&'static str>,
    /// Which form, version, table or case of the file.
    pub variant: &'static str,
    pub operations: Vec<Operation>,
    pub level: Level,
    /// The test function's name.
    pub test: &'static str,
    /// Its file, from the repository's root.
    pub file: &'static str,
    /// Whether the test's body was read when the line was written, or its name alone.
    pub body_read: bool,
    /// The words of [`PROFILES`] and [`TEXTS`] the test is of. Empty: the test is of no one episode or encoding, or
    /// its line does not say which.
    pub of: Vec<&'static str>,
}

fn parse(line: &'static str) -> Option<Proof> {
    let mut parts = line.split(" | ").map(str::trim);
    let kinds: Vec<_> = parts.next()?.split_whitespace().collect();
    let variant = parts.next()?;
    let operations = parts
        .next()?
        .split_whitespace()
        .map(Operation::parse)
        .collect::<Option<Vec<_>>>()?;
    let level = match parts.next()? {
        "S" => Level::Fixture,
        real => Level::Real(real.strip_prefix("R:").filter(|v| !v.is_empty())?),
    };
    let test = parts.next()?;
    let file = parts.next()?;
    let body_read = match parts.next()? {
        "opened" => true,
        "named" => false,
        _ => return None,
    };
    // The eighth field may be left out.
    let of: Vec<_> = parts
        .next()
        .map_or_else(Vec::new, |words| words.split_whitespace().collect());
    let known = |word: &&str| PROFILES.iter().chain(&TEXTS).any(|(w, _)| w == word);
    let whole = !kinds.is_empty()
        && !operations.is_empty()
        && of.iter().all(known)
        && parts.next().is_none();
    whole.then_some(Proof {
        kinds,
        variant,
        operations,
        level,
        test,
        file,
        body_read,
        of,
    })
}

fn lines() -> impl Iterator<Item = &'static str> {
    LINES
        .lines()
        .filter(|l| !l.trim().is_empty() && !l.starts_with('#'))
}

/// Every proof, in the file's order.
pub fn proofs() -> Vec<Proof> {
    lines().filter_map(parse).collect()
}

/// Where [`matrix`] stands in `docs/FORMAT_MATRIX.md`, and [`list`] in `docs/FORMAT_EVIDENCE.md`.
pub const MATRIX_START: &str =
    "<!-- evidence:start (made by studio_formats::evidence::matrix; do not edit by hand) -->";
pub const MATRIX_END: &str = "<!-- evidence:end -->";
pub const LIST_START: &str =
    "<!-- proofs:start (made by studio_formats::evidence::list; do not edit by hand) -->";
pub const LIST_END: &str = "<!-- proofs:end -->";
/// Where [`by_profile`] and [`by_text`] stand in `docs/FORMAT_MATRIX.md`.
pub const PROFILES_START: &str =
    "<!-- profiles:start (made by studio_formats::evidence::by_profile; do not edit by hand) -->";
pub const PROFILES_END: &str = "<!-- profiles:end -->";
pub const TEXTS_START: &str =
    "<!-- texts:start (made by studio_formats::evidence::by_text; do not edit by hand) -->";
pub const TEXTS_END: &str = "<!-- texts:end -->";

fn cell(proofs: &[Proof], kinds: &[&str], operation: Operation) -> &'static str {
    let of = |real: bool| {
        proofs.iter().any(|p| {
            p.operations.contains(&operation)
                && p.kinds.iter().any(|k| kinds.contains(k))
                && matches!(p.level, Level::Real(_)) == real
        })
    };
    match (of(false), of(true)) {
        (true, true) => "both",
        (true, false) => "fixture",
        (false, true) => "real files",
        (false, false) => "–",
    }
}

fn spelled(kinds: &[&str]) -> String {
    let files: Vec<String> = kinds.iter().map(|k| format!("`.{k}`")).collect();
    files.join(" ")
}

/// Each kind of file against each operation: whether a test of the studio proves it, on a file the test makes
/// (`fixture`), on a real client's files (`real files`), on `both`, or on neither. One row a registry rule, in the
/// registry's order, then the model files of other programs.
pub fn matrix() -> String {
    let proofs = proofs();
    let mut out = String::from("| Files |");
    for o in Operation::ALL {
        out.push_str(&format!(" {} |", o.heading()));
    }
    out.push_str("\n|---|");
    out.push_str(&"---|".repeat(Operation::ALL.len()));
    out.push('\n');
    let rows = registry::kinds()
        .map(|(extensions, _)| extensions)
        .chain(FROM_OTHER_PROGRAMS.iter().map(std::slice::from_ref));
    for kinds in rows {
        out.push_str(&format!("| {} |", spelled(kinds)));
        for o in Operation::ALL {
            out.push_str(&format!(" {} |", cell(&proofs, kinds, o)));
        }
        out.push('\n');
    }
    out
}

/// [`matrix`] again for the proofs that say what they are of: a row for each of `words` and each kind of file a
/// proof of it names, in the registry's order. A word no proof is of has one row, which says so.
fn narrowed(first: &str, words: &[(&str, &str)]) -> String {
    let all = proofs();
    let mut out = format!("| {first} | Files |");
    for o in Operation::ALL {
        out.push_str(&format!(" {} |", o.heading()));
    }
    out.push_str("\n|---|---|");
    out.push_str(&"---|".repeat(Operation::ALL.len()));
    out.push('\n');
    for (word, name) in words {
        let of: Vec<Proof> = all
            .iter()
            .filter(|p| p.of.contains(word))
            .cloned()
            .collect();
        let rows: Vec<_> = registry::kinds()
            .map(|(extensions, _)| extensions)
            .filter(|kinds| of.iter().any(|p| p.kinds.iter().any(|k| kinds.contains(k))))
            .collect();
        if rows.is_empty() {
            out.push_str(&format!("| {name} | no proof |"));
            out.push_str(&" – |".repeat(Operation::ALL.len()));
            out.push('\n');
        }
        for kinds in rows {
            out.push_str(&format!("| {name} | {} |", spelled(kinds)));
            for o in Operation::ALL {
                out.push_str(&format!(" {} |", cell(&of, kinds, o)));
            }
            out.push('\n');
        }
    }
    out
}

/// Each episode profile against each operation, a row a kind of file: what a test proves of that episode's form of
/// the file. A proof that does not say which episode it is of is not here; [`matrix`] has it.
pub fn by_profile() -> String {
    narrowed("Profile", &PROFILES)
}

/// The same for the ways a text is held.
pub fn by_text() -> String {
    narrowed("Text", &TEXTS)
}

/// Every proof as a row: the files, which form of them, what is proven, on what, and the test that proves it.
pub fn list() -> String {
    let mut out = String::from(
        "| Files | Which | Of | Proven | On | Test | Its body |\n|---|---|---|---|---|---|---|\n",
    );
    for p in proofs() {
        let proven: Vec<_> = p.operations.iter().map(|o| o.heading()).collect();
        let on = match p.level {
            Level::Fixture => "a file the test makes, on every run".to_owned(),
            Level::Real(variable) => format!("real files, where `{variable}` names them"),
        };
        let named = |word: &&str| PROFILES.iter().chain(&TEXTS).find(|(w, _)| w == word);
        let of: Vec<_> =
            p.of.iter()
                .filter_map(named)
                .map(|(_, name)| *name)
                .collect();
        out.push_str(&format!(
            "| {} | {} | {} | {} | {} | `{}` in `{}` | {} |\n",
            spelled(&p.kinds),
            p.variant,
            if of.is_empty() {
                "–".to_owned()
            } else {
                of.join(", ")
            },
            proven.join(", "),
            on,
            p.test,
            p.file,
            if p.body_read { "read" } else { "not read" }
        ));
    }
    out
}

/// Kinds the registry says the studio does not write, though a test of the application stages one into a client.
/// An archive is written through its change list and never opened as a file of its own, so it is left out.
pub fn written_but_called_read_only() -> Vec<&'static str> {
    const ARCHIVE: &[&str] = &["sah", "saf"];
    let proofs = proofs();
    registry::kinds()
        .filter(|(_, support)| *support != SupportLevel::Editable)
        .flat_map(|(extensions, _)| extensions.iter().copied())
        .filter(|k| !ARCHIVE.contains(k))
        .filter(|k| {
            proofs.iter().any(|p| {
                p.kinds.contains(k)
                    && p.file.starts_with("src-tauri/")
                    && p.operations.contains(&Operation::Stage)
            })
        })
        .collect()
}

#[cfg(test)]
#[allow(clippy::expect_used, clippy::unwrap_used, clippy::panic)]
mod tests {
    use super::*;

    const ROOT: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/../../");

    fn read(path: &str) -> String {
        std::fs::read_to_string(format!("{ROOT}{path}"))
            .unwrap_or_else(|e| panic!("{path}: {e}"))
            .replace("\r\n", "\n")
    }

    /// The attribute and comment lines that stand over a function: up from it to the item before.
    fn over<'a>(source: &'a str, function: &str) -> Vec<&'a str> {
        let named = format!("fn {function}(");
        let at: Vec<_> = source.match_indices(&named).collect();
        assert_eq!(at.len(), 1, "{function}: found {} times", at.len());
        source[..at[0].0]
            .rsplit('\n')
            .skip(1)
            .map(str::trim)
            .take_while(|l| !l.is_empty() && *l != "}")
            .collect()
    }

    #[test]
    fn every_line_of_the_file_is_a_proof() {
        let all: Vec<_> = lines().collect();
        for line in &all {
            assert!(parse(line).is_some(), "not a proof: {line}");
        }
        assert!(all.len() > 150, "the file is the whole list");
    }

    /// A proof names a test that is there, once, in the file it says; one said to run always is not set aside, and
    /// one said to need real files is set aside or reads the variable it names.
    #[test]
    fn every_proof_names_a_test_that_is_there_and_runs_when_it_says() {
        for p in proofs() {
            let source = read(p.file);
            let over = over(&source, p.test);
            let what = format!("{} in {}", p.test, p.file);
            assert!(over.iter().any(|l| l.starts_with("#[test]")), "{what}");
            let set_aside = over.iter().any(|l| l.starts_with("#[ignore"));
            match p.level {
                Level::Fixture => assert!(!set_aside, "{what} does not run on every run"),
                Level::Real(variable) => assert!(
                    set_aside || source.contains(variable),
                    "{what} neither waits for real files nor reads {variable}"
                ),
            }
        }
    }

    #[test]
    fn every_kind_a_proof_names_is_one_the_registry_knows() {
        for p in proofs() {
            for kind in &p.kinds {
                let known = registry::classify(&format!("x.{kind}"), None).id != "unknown";
                assert!(
                    known || FROM_OTHER_PROGRAMS.contains(kind),
                    ".{kind} ({})",
                    p.test
                );
            }
        }
    }

    /// What the studio answers for a kind of file is not less than what its own tests show it doing: a kind a test
    /// of the application saves into a client is one the registry calls written.
    #[test]
    fn a_kind_the_application_stages_is_not_called_read_only() {
        assert_eq!(written_but_called_read_only(), Vec::<&str>::new());
    }

    fn between<'a>(doc: &'a str, start: &str, end: &str) -> &'a str {
        let from = doc.find(start).expect("the start marker") + start.len();
        let to = doc.find(end).expect("the end marker");
        doc[from..to].trim()
    }

    /// The two documents hold the tables as the code gives them. To bring one up to date, put what this test prints
    /// between its two marker lines.
    #[test]
    fn the_tables_in_the_documents_are_the_ones_the_code_gives() {
        let made = matrix();
        let doc = read("docs/FORMAT_MATRIX.md");
        assert_eq!(
            between(&doc, MATRIX_START, MATRIX_END),
            made.trim(),
            "docs/FORMAT_MATRIX.md is not the code's:\n{made}"
        );
        let made = list();
        let doc = read("docs/FORMAT_EVIDENCE.md");
        assert_eq!(
            between(&doc, LIST_START, LIST_END),
            made.trim(),
            "docs/FORMAT_EVIDENCE.md is not the code's:\n{made}"
        );
        let doc = read("docs/FORMAT_MATRIX.md");
        let made = by_profile();
        assert_eq!(
            between(&doc, PROFILES_START, PROFILES_END),
            made.trim(),
            "the table by profile in docs/FORMAT_MATRIX.md is not the code's:\n{made}"
        );
        let made = by_text();
        assert_eq!(
            between(&doc, TEXTS_START, TEXTS_END),
            made.trim(),
            "the table by text in docs/FORMAT_MATRIX.md is not the code's:\n{made}"
        );
    }

    /// The profiles a proof may be of are the studio's built-in ones, Episode 4.5, and a profile of the user's.
    /// Episode 4.5 has no proof, and its row says so: a proof of Episode 4 or of 5 is not one of 4.5.
    #[test]
    fn the_profiles_are_the_built_in_ones_and_episode_4_5_has_no_proof() {
        let built_in: Vec<String> = studio_tables::sdata::profiles::builtins()
            .into_iter()
            .map(|p| p.id.to_string())
            .collect();
        let here: Vec<_> = PROFILES
            .iter()
            .map(|(word, _)| *word)
            .filter(|w| !["ep4.5", "custom"].contains(w))
            .collect();
        assert_eq!(here, built_in);
        assert!(proofs().iter().all(|p| !p.of.contains(&"ep4.5")));
        let made = by_profile();
        let row = made
            .lines()
            .find(|l| l.starts_with("| Episode 4.5 |"))
            .expect("a row for Episode 4.5");
        assert!(row.starts_with("| Episode 4.5 | no proof |"));
        assert_eq!(row.matches('–').count(), Operation::ALL.len());
        // Every other profile has a proof of its tables.
        for (word, name) in PROFILES.iter().filter(|(w, _)| *w != "ep4.5") {
            let tables = format!("| {name} | `.sdata` |");
            assert!(made.lines().any(|l| l.starts_with(&tables)), "{word}");
        }
    }

    #[test]
    fn a_cell_says_what_its_proofs_stand_on() {
        let made = matrix();
        let row = |files: &str| {
            made.lines()
                .find(|l| l.starts_with(&format!("| {files} |")))
                .unwrap_or_else(|| panic!("no row for {files}"))
                .to_owned()
        };
        // An item table: read and saved unchanged on a made file and on real ones.
        assert!(row("`.sdata`").starts_with("| `.sdata` | fixture | both |"));
        // A body-part list is read, edited and reopened on a made file, saved unchanged and refused on a made file and
        // on real ones, and nothing more: the other five cells say so.
        let body_parts = row("`.mlt`");
        assert!(body_parts.starts_with("| `.mlt` | fixture | both | fixture | – |"));
        assert_eq!(body_parts.matches('–').count(), Operation::ALL.len() - 5);
        // Kinds with no proof here: their whole row says so.
        let unproven = row("`.tol` `.bat` `.bin` `.db` `.dg_pv`");
        assert_eq!(unproven.matches('–').count(), Operation::ALL.len());
        // Every registry rule is a row, and the three model files of other programs after them.
        assert_eq!(
            made.lines().count(),
            registry::kinds().count() + FROM_OTHER_PROGRAMS.len() + 2
        );
    }
}
