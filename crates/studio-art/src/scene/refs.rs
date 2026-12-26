//! Pictures a scene's objects are drawn with, named by where they are kept.

/// A picture a scene names.
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Reference {
    /// Where it is: a path beside the project file, with `/` between its parts, or a whole path.
    pub path: String,
    /// The SHA-256 of the file when it was named, in hex, and its size.
    pub sha256: String,
    pub size: u64,
}

use std::path::{Component, Path, PathBuf};

use studio_base::crypto::sha256;

/// What became of a picture a scene names.
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize)]
#[serde(tag = "state", rename_all = "camelCase")]
pub enum Found {
    /// The file is there and is the one that was named.
    Same,
    /// A file is there, and it is not what was named: it was changed outside the studio.
    Changed { sha256: String, size: u64 },
    /// No file is there, or it cannot be read.
    Missing { why: String },
}

fn parts(path: &Path) -> Option<Vec<String>> {
    let mut out = Vec::new();
    for part in path.components() {
        match part {
            Component::Prefix(p) => out.push(p.as_os_str().to_str()?.to_ascii_lowercase()),
            Component::RootDir => out.push(String::new()),
            Component::CurDir => {}
            Component::ParentDir => {
                out.pop()?;
            }
            Component::Normal(name) => out.push(name.to_str()?.to_owned()),
        }
    }
    Some(out)
}

/// How many folders a reference climbs out of the project's folder at most: beyond that the whole path is kept.
const MOST_UP: usize = 3;

/// `file` as a project in the folder `folder` names it: beside the project (`pictures/blade.dds`,
/// `../shared/blade.dds`) when both lie under one root and the way is short, else the whole path. A reference beside
/// the project still leads to its file after the folder that holds both is moved.
pub fn named(folder: &Path, file: &Path) -> String {
    let whole = || file.to_string_lossy().replace('\\', "/");
    let (Some(from), Some(to)) = (parts(folder), parts(file)) else {
        return whole();
    };
    let same = |a: &str, b: &str| {
        if cfg!(windows) {
            a.eq_ignore_ascii_case(b)
        } else {
            a == b
        }
    };
    let shared = (from.iter().zip(&to))
        .take_while(|(a, b)| same(a, b))
        .count();
    let up = from.len() - shared;
    // Nothing shared, or only the root: another drive or another tree.
    if shared < 2 || up > MOST_UP || shared >= to.len() {
        return whole();
    }
    let mut out: Vec<&str> = vec![".."; up];
    out.extend(to[shared..].iter().map(String::as_str));
    out.join("/")
}

/// Where a reference of a project in `folder` leads.
pub fn resolved(folder: &Path, path: &str) -> PathBuf {
    let path = Path::new(path);
    if path.is_absolute() || path.has_root() {
        path.to_path_buf()
    } else {
        folder.join(path)
    }
}

/// The file `bytes` at `path`, as a scene names it.
pub fn reference(folder: &Path, file: &Path, bytes: &[u8]) -> Reference {
    Reference {
        path: named(folder, file),
        sha256: crate::edit::project::hex(&sha256(bytes)),
        size: bytes.len() as u64,
    }
}

/// Looks at the file a reference of a project in `folder` leads to.
pub fn found(folder: &Path, reference: &Reference) -> Found {
    let at = resolved(folder, &reference.path);
    match std::fs::read(&at) {
        Ok(bytes) => {
            let sum = crate::edit::project::hex(&sha256(&bytes));
            if sum == reference.sha256 {
                Found::Same
            } else {
                Found::Changed {
                    sha256: sum,
                    size: bytes.len() as u64,
                }
            }
        }
        Err(e) => Found::Missing {
            why: match e.kind() {
                std::io::ErrorKind::NotFound => "No file is there.".to_owned(),
                _ => format!("The file there cannot be read: {e}."),
            },
        },
    }
}

#[cfg(test)]
#[path = "refs_tests.rs"]
mod tests;
