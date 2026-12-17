//! The project manifest: a client's work (its change list and settings) kept in a folder the user picks.

use std::path::{Component, Path, PathBuf, Prefix};

use serde::{Deserialize, Serialize};

use crate::error::{CommandError, CommandResult};
use crate::state::AppState;

pub const MANIFEST_FILE: &str = "data-studio-project.json";
/// What a manifest's file name ends with: the first releases wrote another name with this ending.
const MANIFEST_ENDING: &str = "-project.json";
/// The manifest format this build reads and writes.
pub const MANIFEST_VERSION: u32 = 4;

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct ProjectManifest {
    pub format_version: u32,
    pub name: String,
    /// The client's folder. Never written to by default.
    pub client_root: PathBuf,
    /// The client's data.sah.
    #[serde(default)]
    pub archives: Vec<PathBuf>,
    /// Code page of the client's texts (WHATWG label, for example `windows-1252`).
    #[serde(default)]
    pub text_code_page: Option<String>,
    pub created_ms: u64,
    pub modified_ms: u64,
}

/// A manifest and the folder that holds it.
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Project {
    pub dir: PathBuf,
    pub manifest: ProjectManifest,
}

pub fn now_ms() -> u64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_millis() as u64)
        .unwrap_or(0)
}

/// The manifest file in the project folder `dir`: [`MANIFEST_FILE`], or the one file there with its ending; the path
/// [`MANIFEST_FILE`] would have when there is none.
pub(crate) fn manifest_file(dir: &Path) -> PathBuf {
    let own = dir.join(MANIFEST_FILE);
    if own.is_file() {
        return own;
    }
    let ends = |path: &PathBuf| {
        path.is_file()
            && path
                .file_name()
                .is_some_and(|n| n.to_string_lossy().ends_with(MANIFEST_ENDING))
    };
    let mut found = std::fs::read_dir(dir)
        .into_iter()
        .flatten()
        .filter_map(|e| e.ok().map(|e| e.path()))
        .filter(ends);
    match (found.next(), found.next()) {
        (Some(one), None) => one,
        _ => own,
    }
}

impl Project {
    /// Opens the project in the folder `path`, or the one whose manifest `path` is.
    pub fn open(path: &Path) -> CommandResult<Self> {
        let (dir, file) = if path.is_dir() {
            (path.to_path_buf(), manifest_file(path))
        } else {
            (
                path.parent().map(Path::to_path_buf).unwrap_or_default(),
                path.to_path_buf(),
            )
        };
        let text = std::fs::read_to_string(&file)
            .map_err(|e| CommandError::new("io", format!("{}: {e}", file.display())))?;
        let manifest: ProjectManifest = serde_json::from_str(&text)?;
        if manifest.format_version != MANIFEST_VERSION {
            return Err(CommandError::new(
                "unsupported",
                format!(
                    "{} is project format v{}: this build opens v{MANIFEST_VERSION}",
                    file.display(),
                    manifest.format_version
                ),
            ));
        }
        Ok(Self { dir, manifest })
    }

    /// Writes the manifest atomically, over the file it was read from.
    pub fn save(&self) -> CommandResult<()> {
        let text = serde_json::to_string_pretty(&self.manifest)?;
        studio_formats::archive::extract::write_atomically(
            &manifest_file(&self.dir),
            text.as_bytes(),
        )?;
        Ok(())
    }
}

/// Refuses a folder the studio would write into when it is the client folder or lies inside it. `what` starts the
/// message ("The project folder").
pub fn refuse_inside_client(path: &Path, client_root: &Path, what: &str) -> CommandResult<()> {
    let Some(depth) = depth_below(path, client_root) else {
        return Ok(());
    };
    let relation = if depth == 0 {
        "is the client folder"
    } else {
        "is inside the client folder"
    };
    Err(CommandError::new(
        "invalid_input",
        format!(
            "{what} {} {relation} {}: the studio never writes into the client. Choose a folder outside it.",
            path.display(),
            client_root.display()
        ),
    ))
}

/// Refuses an export's file or folder in an open client's folder, or in the open project's client folder.
pub(crate) fn refuse_export_into(state: &AppState, target: &Path, what: &str) -> CommandResult<()> {
    crate::legacy::refuse_into_clients(state, target, what)?;
    match state.project() {
        Ok(project) => refuse_inside_client(target, &project.manifest.client_root, what),
        Err(e) if e.code == "no_project" => Ok(()),
        Err(e) => Err(e),
    }
}

/// Whether `path` is a drive or a network share itself.
pub(crate) fn is_drive(path: &Path) -> bool {
    comparable(path).len() <= 1
}

/// How many folders below `root` the path lies (`Some(0)`: the same folder), or `None` when it is outside. Neither
/// path has to exist. Both are compared in one spelling ([`comparable`]) component by component, never as strings, so
/// `client-work` beside `client` is outside it. A root that resolves to nothing contains nothing. Spellings that
/// resolve to different text for the same folder (an administrative share `\\host\C$\...` or another share of a local
/// folder, a host name and its address) are caught by a second pass that compares folders by identity
/// ([`same_folder_depth`]).
pub(crate) fn depth_below(path: &Path, root: &Path) -> Option<usize> {
    let root_key = comparable(root);
    let path_key = comparable(path);
    if root_key.is_empty() {
        return None;
    }
    if path_key.len() >= root_key.len() && path_key[..root_key.len()] == root_key[..] {
        return Some(path_key.len() - root_key.len());
    }
    same_folder_depth(path, root)
}

/// How many folders below `root` the path lies, found by file identity: the path's existing ancestors (itself
/// included), nearest first, are each compared with `root` as the file system identifies a folder (volume serial
/// number and file index on Windows, device and inode elsewhere), so any two spellings of one folder match, whatever
/// share or host name they go through. `None` when `root` cannot be opened or no ancestor is it.
fn same_folder_depth(path: &Path, root: &Path) -> Option<usize> {
    let root = same_file::Handle::from_path(root).ok()?;
    lexical(path)
        .ancestors()
        .enumerate()
        .find(|(_, dir)| same_file::Handle::from_path(dir).is_ok_and(|h| h == root))
        .map(|(depth, _)| depth)
}

/// `path` made absolute, with `.` and `..` resolved lexically (before anything is looked up, so `new\..\..\client`
/// cannot step past a folder that does not exist yet).
fn lexical(path: &Path) -> PathBuf {
    let absolute = std::path::absolute(path).unwrap_or_else(|_| path.to_path_buf());
    let mut lexical = PathBuf::new();
    for c in absolute.components() {
        match c {
            Component::CurDir => {}
            Component::ParentDir => {
                lexical.pop();
            }
            other => lexical.push(other.as_os_str()),
        }
    }
    lexical
}

/// One spelling of a path, for comparisons only: [`lexical`], then the nearest existing ancestor resolved by the file
/// system (junctions, symbolic links, short names), the rest appended. Then one key per component: the prefix without
/// its `\\?\` (`\\?\C:` and `C:` are one drive, `\\?\UNC\s\sh` and `\\s\sh` one share), names folded to lower case on
/// Windows, where paths are case-insensitive. Two shares of one folder, or a drive and a share of it, still give
/// different keys ([`depth_below`] compares those by identity). A canonical path starts with `\\?\`, so the result is
/// never stored or shown.
pub(crate) fn comparable(path: &Path) -> Vec<String> {
    let lexical = lexical(path);
    let mut existing = lexical.as_path();
    let mut tail = Vec::new();
    let resolved = loop {
        if let Ok(mut canonical) = std::fs::canonicalize(existing) {
            canonical.extend(tail.iter().rev());
            break canonical;
        }
        match (existing.parent(), existing.file_name()) {
            (Some(parent), Some(name)) => {
                tail.push(name);
                existing = parent;
            }
            // Nothing exists, not even the root: compare as written.
            _ => break lexical.clone(),
        }
    };
    key(&resolved)
}

/// One key per component of an already resolved path: the drive or share without its `\\?\`, names folded to lower
/// case on Windows; the root and any `.` or `..` left drop out.
fn key(path: &Path) -> Vec<String> {
    path.components()
        .filter_map(|c| match c {
            Component::Prefix(prefix) => Some(match prefix.kind() {
                Prefix::Disk(d) | Prefix::VerbatimDisk(d) => {
                    format!("{}:", char::from(d).to_ascii_lowercase())
                }
                Prefix::UNC(server, share) | Prefix::VerbatimUNC(server, share) => {
                    format!(r"\\{}\{}", fold_case(server), fold_case(share))
                }
                Prefix::Verbatim(name) | Prefix::DeviceNS(name) => fold_case(name),
            }),
            Component::Normal(name) => Some(fold_case(name)),
            Component::RootDir | Component::CurDir | Component::ParentDir => None,
        })
        .collect()
}

fn fold_case(name: &std::ffi::OsStr) -> String {
    let name = name.to_string_lossy();
    if cfg!(windows) {
        name.to_lowercase()
    } else {
        name.into_owned()
    }
}

#[cfg(test)]
mod tests {
    #![allow(clippy::unwrap_used)]
    use super::*;

    fn project(dir: &Path, client: &Path) -> Project {
        Project {
            dir: dir.to_path_buf(),
            manifest: ProjectManifest {
                format_version: MANIFEST_VERSION,
                name: "Test".to_owned(),
                client_root: client.to_path_buf(),
                archives: vec![client.join("data.sah")],
                text_code_page: None,
                created_ms: 1,
                modified_ms: 1,
            },
        }
    }

    #[test]
    fn a_saved_project_opens_by_its_folder_and_by_its_file() {
        let dir = tempfile::tempdir().unwrap();
        let saved = project(dir.path(), Path::new("client"));
        saved.save().unwrap();
        for path in [dir.path().to_path_buf(), dir.path().join(MANIFEST_FILE)] {
            let opened = Project::open(&path).unwrap();
            assert_eq!(opened.dir, dir.path());
            assert_eq!(opened.manifest, saved.manifest);
        }
    }

    /// A project of the first releases: another file name, fields this build does not have. It is saved where it was.
    #[test]
    fn a_project_under_the_first_name_opens_and_is_saved_in_place() {
        let dir = tempfile::tempdir().unwrap();
        let file = dir.path().join("old-project.json");
        let text = r#"{"formatVersion":4,"name":"P","clientRoot":"c","keys":{"masterKey":null},"archives":["c\\data.sah"],
            "outputDir":null,"createdMs":1,"modifiedMs":2}"#;
        std::fs::write(&file, text).unwrap();
        let mut opened = Project::open(dir.path()).unwrap();
        assert_eq!(opened.manifest.archives.len(), 1);
        opened.manifest.name = "Q".to_owned();
        opened.save().unwrap();
        assert!(!dir.path().join(MANIFEST_FILE).exists());
        assert_eq!(Project::open(dir.path()).unwrap().manifest.name, "Q");
    }

    #[test]
    fn another_format_version_is_refused_and_left_alone() {
        let dir = tempfile::tempdir().unwrap();
        let file = dir.path().join(MANIFEST_FILE);
        let text =
            r#"{"formatVersion":1,"name":"P","clientRoot":"c","createdMs":1,"modifiedMs":2}"#;
        std::fs::write(&file, text).unwrap();
        assert_eq!(Project::open(dir.path()).unwrap_err().code, "unsupported");
        assert_eq!(std::fs::read_to_string(&file).unwrap(), text);
    }

    /// `dir` is refused as inside the client.
    fn assert_refused(dir: &Path, client: &Path) {
        let err = refuse_inside_client(dir, client, "The folder").unwrap_err();
        assert_eq!(err.code, "invalid_input", "{}", err.message);
        assert!(
            err.message
                .contains("the studio never writes into the client"),
            "{}",
            err.message
        );
    }

    fn with_trailing_separator(path: &Path) -> PathBuf {
        let mut s = path.as_os_str().to_owned();
        s.push(std::path::MAIN_SEPARATOR_STR);
        PathBuf::from(s)
    }

    #[test]
    fn project_folder_inside_the_client_is_refused() {
        let dir = tempfile::tempdir().unwrap();
        let client = dir.path().join("Client");
        std::fs::create_dir_all(client.join("Data")).unwrap();
        std::fs::write(client.join("game.exe"), "x").unwrap();

        // The client folder itself, also written with a trailing separator, on either side.
        assert_refused(&client, &client);
        assert_refused(&with_trailing_separator(&client), &client);
        assert_refused(&client, &with_trailing_separator(&client));
        // An existing folder inside it, and folders that do not exist yet, one or several levels down.
        assert_refused(&client.join("Data"), &client);
        assert_refused(&client.join("proj"), &client);
        assert_refused(&client.join("a").join("b").join("proj"), &client);
        // A path that reaches the client through `..`, past folders that do not exist.
        let dotted = dir
            .path()
            .join("sibling")
            .join("new")
            .join("..")
            .join("..")
            .join("Client")
            .join("proj");
        assert_refused(&dotted, &client);
        assert!(!dir.path().join("sibling").exists());
        // `.` components change nothing.
        assert_refused(&client.join(".").join("proj"), &client);

        // A `\\?\` (canonical) spelling on one side only.
        let canonical_client = std::fs::canonicalize(&client).unwrap();
        assert_refused(&client.join("proj"), &canonical_client);
        assert_refused(&canonical_client.join("proj"), &client);

        // Nothing above was created.
        let mut names: Vec<_> = std::fs::read_dir(&client)
            .unwrap()
            .map(|e| e.unwrap().file_name())
            .collect();
        names.sort();
        assert_eq!(names, ["Data", "game.exe"]);
    }

    #[cfg(windows)]
    #[test]
    fn project_folder_inside_the_client_is_refused_in_any_case() {
        let dir = tempfile::tempdir().unwrap();
        let client = dir.path().join("Client");
        std::fs::create_dir_all(&client).unwrap();
        assert_refused(&dir.path().join("CLIENT"), &client);
        assert_refused(&dir.path().join("client").join("Proj"), &client);
        assert_refused(&client.join("proj"), &dir.path().join("cLiEnT"));
        assert!(!client.join("Proj").exists());
        assert!(!client.join("proj").exists());
    }

    #[test]
    fn depth_below_compares_components_of_paths_that_need_not_exist() {
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path().join("a").join("b");
        assert_eq!(depth_below(&root, &root), Some(0));
        assert_eq!(depth_below(&root.join("c").join("d"), &root), Some(2));
        assert_eq!(depth_below(&dir.path().join("a").join("bc"), &root), None);
        assert_eq!(depth_below(&dir.path().join("a"), &root), None);
        assert_eq!(
            depth_below(&root, Path::new("")),
            None,
            "an empty root holds nothing"
        );
        assert!(!dir.path().join("a").exists());
    }

    /// The spelling rules alone, on paths nothing resolves (no file system): a canonicalised side compares with a
    /// plain one, case does not matter, and a name that only starts with the root's is outside it.
    #[cfg(windows)]
    #[test]
    fn keys_ignore_verbatim_prefixes_case_and_trailing_separators() {
        let k = |s: &str| key(Path::new(s));
        assert_eq!(k(r"\\?\C:\Client\Proj"), k(r"c:\client\proj\"));
        assert_eq!(k(r"\\?\C:\Client\Proj"), ["c:", "client", "proj"]);
        assert_eq!(k(r"\\?\UNC\Srv\Share\A"), k(r"\\srv\share\a"));
        assert_eq!(k(r"\\srv\share\a"), [r"\\srv\share", "a"]);
        assert!(!k(r"C:\client-work").starts_with(&k(r"C:\client")));
        assert!(k(r"C:\CLIENT\data").starts_with(&k(r"\\?\c:\Client")));
        assert!(!k(r"D:\client").starts_with(&k(r"C:\client")));
    }

    /// `path` spelled through this machine's administrative share of its drive (`\\localhost\C$\...`), or `None` when
    /// it has no drive letter.
    #[cfg(windows)]
    fn admin_share_spelling(path: &Path) -> Option<PathBuf> {
        let absolute = std::path::absolute(path).ok()?;
        let mut components = absolute.components();
        let Some(Component::Prefix(prefix)) = components.next() else {
            return None;
        };
        let letter = match prefix.kind() {
            Prefix::Disk(d) | Prefix::VerbatimDisk(d) => char::from(d),
            _ => return None,
        };
        let mut shared = PathBuf::from(format!(r"\\localhost\{letter}$\"));
        for c in components {
            if let Component::Normal(name) = c {
                shared.push(name);
            }
        }
        Some(shared)
    }

    /// The client folder typed through a share: the spellings differ as text, so only the identity pass can see that
    /// they are one folder. Skipped when this machine's administrative share is not reachable.
    #[cfg(windows)]
    #[test]
    fn a_share_spelling_of_the_client_folder_is_refused() {
        let dir = tempfile::tempdir().unwrap();
        let client = dir.path().join("client");
        std::fs::create_dir_all(client.join("Data")).unwrap();
        let Some(shared) = admin_share_spelling(&client).filter(|p| p.is_dir()) else {
            eprintln!(
                "skipped: no administrative share of {} is reachable",
                client.display()
            );
            return;
        };
        assert!(
            !comparable(&shared).starts_with(&comparable(&client)),
            "the spellings must differ as text for this test to mean anything"
        );
        assert_refused(&shared, &client);
        assert_refused(&shared.join("proj"), &client);
        assert_refused(&shared.join("Data").join("proj"), &client);
        assert_refused(&client.join("proj"), &shared);
        assert_eq!(depth_below(&shared.join("a").join("b"), &client), Some(2));
        let err = refuse_inside_client(&shared.join("output"), &client, "The build output folder")
            .unwrap_err();
        assert!(err.message.contains("is inside the client folder"));
        // Outside stays outside, through the share too.
        let sibling = admin_share_spelling(&dir.path().join("client-work")).unwrap();
        assert_eq!(depth_below(&sibling, &client), None);
        assert_eq!(
            depth_below(&admin_share_spelling(dir.path()).unwrap(), &client),
            None
        );
        let mut names: Vec<_> = std::fs::read_dir(&client)
            .unwrap()
            .map(|e| e.unwrap().file_name())
            .collect();
        names.sort();
        assert_eq!(names, ["Data"]);
    }

    #[test]
    fn a_folder_beside_or_above_the_client_is_allowed() {
        let dir = tempfile::tempdir().unwrap();
        let client = dir.path().join("client");
        std::fs::create_dir_all(&client).unwrap();
        for folder in [
            dir.path().join("projects").join("live"),
            dir.path().join("client-work"),
            dir.path().join("clientproj"),
            std::fs::canonicalize(dir.path()).unwrap().join("canonical"),
            dir.path().to_path_buf(),
        ] {
            refuse_inside_client(&folder, &client, "The folder").unwrap();
        }
    }
}
