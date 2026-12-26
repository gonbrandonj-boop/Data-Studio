//! The studio's name and the folders that follow from it.

use std::path::PathBuf;

/// The product's name, as its window says it; also its folder under `%LOCALAPPDATA%`, where its work is kept.
pub const NAME: &str = "Data Studio";

/// Its settings folder under `%APPDATA%`: the identifier in `tauri.conf.json`.
pub const SETTINGS_FOLDER: &str = "dev.datastudio.app";

/// Which build this is: its version and the revision of the source it was made from, as `build.rs` read them from
/// git when it was built. Nothing here is guessed: what git did not say is said as not known.
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Build {
    pub version: &'static str,
    /// The revision's first twelve digits; none: built outside a git checkout.
    pub revision: Option<&'static str>,
    /// A release build. A development build makes no claim about its tree.
    pub release: bool,
    /// Of a release build: whether every file was as the revision has it. None: not known.
    pub clean: Option<bool>,
}

/// This build.
pub fn build() -> Build {
    build_of(
        env!("CARGO_PKG_VERSION"),
        env!("STUDIO_BUILD_REVISION"),
        env!("STUDIO_BUILD_TREE"),
        env!("STUDIO_BUILD_RELEASE"),
    )
}

fn build_of(version: &'static str, revision: &'static str, tree: &str, release: &str) -> Build {
    let release = release == "true";
    let hex = revision.len() == 12 && revision.bytes().all(|b| b.is_ascii_hexdigit());
    let clean = match tree {
        "clean" => Some(true),
        "changed" => Some(false),
        _ => None,
    };
    Build {
        version,
        revision: hex.then_some(revision),
        release,
        clean: clean.filter(|_| release && hex),
    }
}

impl Build {
    /// One line for the log: the version, the revision, and what is not as the revision has it.
    pub fn words(&self) -> String {
        let revision = self.revision.unwrap_or("revision not known");
        let kind = match (self.release, self.clean) {
            (false, _) => ", development build",
            (true, Some(true)) => "",
            (true, Some(false)) => ", with changes that are in no revision",
            (true, None) => ", tree not known",
        };
        format!("{} ({revision}{kind})", self.version)
    }
}

/// Which build this is, for About.
#[tauri::command]
pub fn studio_build() -> Build {
    build()
}

/// The local profile, under which the studio keeps its work in a folder of its [`NAME`]: `%LOCALAPPDATA%`, or on Linux
/// `$XDG_DATA_HOME` (`~/.local/share`). Nothing is created.
pub(crate) fn local_profile() -> Option<PathBuf> {
    if cfg!(windows) {
        folder("LOCALAPPDATA")
    } else {
        folder("XDG_DATA_HOME").or_else(|| Some(folder("HOME")?.join(".local/share")))
    }
}

/// The folder above [`SETTINGS_FOLDER`]: `%APPDATA%`, or on Linux `$XDG_CONFIG_HOME` (`~/.config`), as Tauri takes it.
pub(crate) fn settings_profile() -> Option<PathBuf> {
    if cfg!(windows) {
        folder("APPDATA")
    } else {
        folder("XDG_CONFIG_HOME").or_else(|| Some(folder("HOME")?.join(".config")))
    }
}

/// The absolute folder the environment names; a relative one would follow the folder the studio was started in.
fn folder(variable: &str) -> Option<PathBuf> {
    let named = std::env::var_os(variable).filter(|value| !value.is_empty())?;
    Some(PathBuf::from(named)).filter(|path| cfg!(windows) || path.is_absolute())
}

#[cfg(test)]
#[allow(clippy::unwrap_used)]
mod tests {
    use super::*;

    #[test]
    fn a_build_says_its_revision_and_never_more_than_git_said() {
        let clean = build_of("0.1.2", "de3194b1d77d", "clean", "true");
        assert_eq!(clean.words(), "0.1.2 (de3194b1d77d)");
        assert_eq!(clean.clean, Some(true));
        let changed = build_of("0.1.2", "de3194b1d77d", "changed", "true");
        assert_eq!(
            changed.words(),
            "0.1.2 (de3194b1d77d, with changes that are in no revision)"
        );
        // A development build is rebuilt as files change without asking git again: it says nothing of its tree.
        let dev = build_of("0.1.2", "de3194b1d77d", "clean", "false");
        assert_eq!(
            (dev.clean, dev.words().as_str()),
            (None, "0.1.2 (de3194b1d77d, development build)")
        );
        // No git, or an answer that is no revision: not known, and nothing said of the tree.
        for none in ["", "unknown", "de3194b", "zzzzzzzzzzzz"] {
            let built = build_of("0.1.2", none, "clean", "true");
            assert_eq!((built.revision, built.clean), (None, None), "{none}");
            assert_eq!(built.words(), "0.1.2 (revision not known, tree not known)");
        }
        assert_eq!(
            build_of("0.1.2", "de3194b1d77d", "unknown", "true").clean,
            None
        );
        // This build itself: made in a checkout, so it has a revision; and it is its own package's version.
        let this = build();
        assert_eq!(this.version, env!("CARGO_PKG_VERSION"));
        assert!(this.revision.is_some(), "{this:?}");
        let said = serde_json::to_value(&this).unwrap();
        assert!(
            said.get("revision").is_some()
                && said.get("clean").is_some()
                && said.get("release").is_some()
        );
    }

    fn config() -> serde_json::Value {
        serde_json::from_str(include_str!("../tauri.conf.json")).unwrap_or_default()
    }

    #[test]
    fn the_settings_folder_is_the_configs_identifier() {
        assert_eq!(config()["identifier"], SETTINGS_FOLDER);
    }

    #[test]
    fn the_name_is_the_product_name_and_window_title() {
        let config = config();
        assert_eq!(config["productName"], NAME);
        assert_eq!(config["app"]["windows"][0]["title"], NAME);
    }
}
