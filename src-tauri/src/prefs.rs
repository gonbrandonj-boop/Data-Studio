//! Studio preferences: `preferences.json` in the settings folder ([`config_dir`]). Same rules as
//! the saved views: a newer or unreadable file is never written over, unknown fields are kept.

use std::path::{Path, PathBuf};
use std::sync::Mutex;

use serde::{Deserialize, Serialize};
use serde_json::{Map, Value};

use crate::error::{CommandError, CommandResult};
use crate::versioned_file;

pub const PREFS_FILE: &str = "preferences.json";
pub const PREFS_VERSION: u32 = 1;
const MAX_FILE: u64 = 1024 * 1024;

static WRITE: Mutex<()> = Mutex::new(());

/// A data.sah key file, and how its server lays out its encrypted index when the user stated it (otherwise the
/// studio finds that by itself). Read as a bare path too, as preferences before layouts kept them.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", from = "SahKeyForm")]
pub struct SahKeyEntry {
    pub path: std::path::PathBuf,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub layout: Option<studio_formats::sah::encryption::Recipe>,
}

/// A recipe file in the library: the recipe, whether it is tried, where it came from and when, and the key file bound
/// to each of its roles (a recipe is tried only with the key files bound to its roles). No key is kept here, only
/// paths.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SahRecipeEntry {
    pub doc: studio_formats::sah::encryption::doc::RecipeDoc,
    #[serde(default = "on")]
    pub enabled: bool,
    #[serde(default)]
    pub source: String,
    #[serde(default)]
    pub added: String,
    #[serde(default)]
    pub roles: std::collections::BTreeMap<String, std::path::PathBuf>,
    /// What an entry that did not read held, kept as it was and written back as it was (never used); `doc` is then a
    /// placeholder and `problem` says why. Set only when the preferences are read.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub unread: Option<Value>,
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub problem: String,
    /// An unread entry's name for the window: the SHA-256 of what the file held, made here when read. The window
    /// sends it back and the entry is matched by it, not by its JSON, which a round trip through the window can change
    /// (`1.0`, integers over 2^53). Never written to the file.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub unread_id: Option<String>,
    /// Whether its script layers may run: the user's choice, off unless turned on.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub scripts: bool,
    /// Whether a recipe that combines its key with the data directly may save: the user's choice, off unless turned
    /// on ([`studio_formats::sah::encryption::doc::RecipeDoc::exposes_keys`]).
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub key_writes: bool,
}

impl SahRecipeEntry {
    /// An entry that did not read: kept as `raw`, off, with a placeholder recipe.
    fn unread(raw: Value, problem: String) -> Self {
        use studio_formats::sah::encryption::doc::{FORMAT, Layer, RecipeDoc, VERSION};
        let doc = RecipeDoc {
            format: FORMAT.into(),
            version: VERSION,
            name: "(unreadable recipe)".into(),
            about: String::new(),
            roles: Vec::new(),
            params: Vec::new(),
            target: Default::default(),
            verify: Default::default(),
            fingerprint: None,
            layers: vec![Layer::Reverse { bits: false }],
        };
        Self {
            doc,
            enabled: false,
            source: String::new(),
            added: String::new(),
            roles: Default::default(),
            unread_id: Some(unread_id(&raw)),
            unread: Some(raw),
            problem,
            scripts: false,
            key_writes: false,
        }
    }
}

/// The preferences as the studio's window is sent them: every recipe entry whole, an unread one too (its placeholder
/// recipe, what it held as `unread`, and `problem`), not as the file keeps it ([`write_recipes`]).
#[derive(Debug, Clone, PartialEq)]
pub struct PrefsView(pub Prefs);

impl Serialize for PrefsView {
    fn serialize<S: serde::Serializer>(&self, s: S) -> Result<S::Ok, S::Error> {
        use serde::ser::Error as _;
        let mut value = serde_json::to_value(&self.0).map_err(S::Error::custom)?;
        if let (Some(fields), false) = (value.as_object_mut(), self.0.sah_recipes.is_empty()) {
            let mut whole = serde_json::to_value(&self.0.sah_recipes).map_err(S::Error::custom)?;
            if let Some(sent) = whole.as_array_mut() {
                for (value, entry) in sent.iter_mut().zip(&self.0.sah_recipes) {
                    if let (Some(fields), None) = (value.as_object_mut(), &entry.unread) {
                        fields.insert("facts".into(), facts(&entry.doc));
                    }
                }
            }
            fields.insert("sahRecipes".into(), whole);
        }
        value.serialize(s)
    }
}

/// What the engine says of a readable recipe, for the Keys dialog (never stored; dropped when the window sends the
/// entry back): whether it exposes its keys and the warning to show then, the roles each script layer sees, its notes.
fn facts(doc: &studio_formats::sah::encryption::doc::RecipeDoc) -> Value {
    use studio_formats::sah::encryption::doc::KEY_WRITES;
    let exposes = doc.exposes_keys();
    serde_json::json!({
        "exposesKeys": exposes,
        "keyWritesWarning": if exposes { KEY_WRITES } else { "" },
        "scriptRoles": doc.script_roles(),
        "notes": doc.notes(),
    })
}

/// The name an unread entry goes by in the window ([`SahRecipeEntry::unread_id`]).
pub(crate) fn unread_id(raw: &Value) -> String {
    hex::encode(studio_formats::crypto::sha256(raw.to_string().as_bytes()))
}

/// An unread entry is written as it was read, the rest as they are.
fn write_recipes<S: serde::Serializer>(
    entries: &[SahRecipeEntry],
    s: S,
) -> Result<S::Ok, S::Error> {
    use serde::ser::SerializeSeq as _;
    let mut seq = s.serialize_seq(Some(entries.len()))?;
    for e in entries {
        match &e.unread {
            Some(raw) => seq.serialize_element(raw)?,
            None => seq.serialize_element(e)?,
        }
    }
    seq.end()
}

/// The library's recipes. One that does not read or check (hand-edited, or from a later studio) is kept as it was,
/// off and marked with why, so the next save does not erase it and the user is told.
fn readable_recipes<'de, D: serde::Deserializer<'de>>(
    d: D,
) -> Result<Vec<SahRecipeEntry>, D::Error> {
    let values = Vec::<Value>::deserialize(d)?;
    Ok(values
        .into_iter()
        .map(
            |v| match serde_json::from_value::<SahRecipeEntry>(v.clone()) {
                // Marks of an unread entry a readable one carries on the disk are dropped, so a save never puts
                // them in its place.
                Ok(e) if e.doc.check().is_ok() => SahRecipeEntry {
                    unread: None,
                    unread_id: None,
                    problem: String::new(),
                    ..e
                },
                Ok(e) => {
                    let why = e.doc.check().err().unwrap_or_default();
                    tracing::warn!(
                        "a data.sah recipe in the preferences does not check, so it is kept off"
                    );
                    SahRecipeEntry::unread(v, format!("it does not check: {why}"))
                }
                Err(e) => {
                    tracing::warn!(
                        "a data.sah recipe in the preferences did not read, so it is kept off"
                    );
                    let mut why = e.to_string();
                    studio_formats::sah::encryption::doc::cut(&mut why, 160);
                    SahRecipeEntry::unread(v, format!("it did not read: {why}"))
                }
            },
        )
        .collect())
}

/// A setting the studio does without: a value that does not fit (hand-edited, or from a later studio) is `None` with a
/// warning, not a file that cannot be read.
fn if_it_fits<'de, D: serde::Deserializer<'de>, T: serde::de::DeserializeOwned>(
    d: D,
) -> Result<Option<T>, D::Error> {
    Ok(
        serde_json::from_value(Value::deserialize(d)?).unwrap_or_else(|e| {
            tracing::warn!("a setting in the preferences did not read, so it is left out: {e}");
            None
        }),
    )
}

#[derive(Deserialize)]
#[serde(untagged)]
enum SahKeyForm {
    Path(std::path::PathBuf),
    Entry {
        path: std::path::PathBuf,
        #[serde(default)]
        layout: Option<Value>,
    },
}

impl From<SahKeyForm> for SahKeyEntry {
    fn from(form: SahKeyForm) -> Self {
        match form {
            SahKeyForm::Path(path) => Self { path, layout: None },
            // A layout this studio cannot read (hand-edited, or from a later one) is dropped with a warning, not the
            // whole preferences: the key then finds its layout by itself.
            SahKeyForm::Entry { path, layout } => {
                let layout = layout.and_then(|v| match serde_json::from_value(v) {
                    Ok(l) => Some(l),
                    Err(e) => {
                        tracing::warn!(
                            "a data.sah key's layout did not read, so it is found by itself: {e}"
                        );
                        None
                    }
                });
                Self { path, layout }
            }
        }
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Prefs {
    #[serde(default = "version_one")]
    pub format_version: u32,
    #[serde(default)]
    pub table_auto_save: bool,
    /// The old client's data folder Quick edit lists.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub old_client_dir: Option<std::path::PathBuf>,
    /// `.sah` and `.patch` open in the studio on a double click ([`crate::legacy::associate`]);
    /// off until the user turns it on.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub associate: bool,
    /// This PC runs the live game, so every Put and every save into an old server's folder are refused here; on
    /// until switched off, also in an older file.
    #[serde(default = "on")]
    pub live_game_pc: bool,
    /// Key files an encrypted old client's `data.sah` is opened with ([`studio_formats::sah::encryption`]), each a
    /// server's own key, and the layout the user stated, if any. Only their paths are kept here, never the keys.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub sah_keys: Vec<SahKeyEntry>,
    /// A private server's `data.spk` key file ([`studio_formats::archive::spk::SpkKeys::read_file`]), tried before
    /// the official client's built-in keys. Only its path is kept here, never the keys.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub spk_key: Option<std::path::PathBuf>,
    /// The recipe library: recipe files tried on an encrypted data.sah ([`studio_formats::sah::encryption::doc`]).
    #[serde(
        default,
        skip_serializing_if = "Vec::is_empty",
        deserialize_with = "readable_recipes",
        serialize_with = "write_recipes"
    )]
    pub sah_recipes: Vec<SahRecipeEntry>,
    /// Where the window was when the studio last ended.
    #[serde(
        default,
        skip_serializing_if = "Option::is_none",
        deserialize_with = "if_it_fits"
    )]
    pub window: Option<crate::window_place::Place>,
    /// The history memory, in megabytes: how much a map's saves may hold so Undo can step back over them
    /// ([`crate::legacy::map_edit::steps`]). None: that module's default.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub history_mb: Option<u32>,
    #[serde(flatten)]
    pub extra: Map<String, Value>,
}

fn version_one() -> u32 {
    PREFS_VERSION
}

fn on() -> bool {
    true
}

impl Default for Prefs {
    fn default() -> Self {
        Self {
            format_version: PREFS_VERSION,
            table_auto_save: false,
            old_client_dir: None,
            associate: false,
            live_game_pc: true,
            sah_keys: Vec::new(),
            spk_key: None,
            sah_recipes: Vec::new(),
            window: None,
            history_mb: None,
            extra: Map::new(),
        }
    }
}

fn left_alone(e: CommandError) -> CommandError {
    if e.code == "invalid_data" && e.message.contains("cannot be read") {
        CommandError::new(
            "invalid_data",
            format!("{}; it is left as it is", e.message),
        )
    } else {
        e
    }
}

/// The app's settings folder under `%APPDATA%`, read from the environment (no `AppHandle`). Nothing is created.
pub fn config_dir() -> CommandResult<PathBuf> {
    std::env::var_os("APPDATA")
        .filter(|value| !value.is_empty())
        .map(|appdata| PathBuf::from(appdata).join(crate::edition::SETTINGS_FOLDER))
        .ok_or_else(|| {
            CommandError::new(
                "io",
                "%APPDATA% is not set: the studio has no settings folder",
            )
        })
}

/// No file: defaults. An unreadable file is refused; a newer one is read.
pub fn load(dir: &Path) -> CommandResult<Prefs> {
    versioned_file::load(dir, PREFS_FILE, MAX_FILE).map_err(left_alone)
}

/// The preferences in the settings folder `state` was started with.
pub(crate) fn of(state: &crate::state::AppState) -> CommandResult<Prefs> {
    let settings = state
        .settings
        .as_deref()
        .ok_or_else(|| CommandError::new("internal", "the studio has no settings folder"))?;
    load(settings)
}

/// Refuses an unreadable or newer file (left untouched); otherwise applies `f` and writes.
pub fn update(dir: &Path, f: impl FnOnce(&mut Prefs)) -> CommandResult<Prefs> {
    update_with(dir, |p| {
        f(p);
        Ok(())
    })
}

/// [`update`] with a change that can be refused: refused, nothing is written.
pub fn update_with(
    dir: &Path,
    f: impl FnOnce(&mut Prefs) -> CommandResult<()>,
) -> CommandResult<Prefs> {
    versioned_file::update(
        dir,
        PREFS_FILE,
        MAX_FILE,
        &WRITE,
        |p: &Prefs| p.format_version,
        PREFS_VERSION,
        f,
    )
    .map_err(left_alone)
}

#[cfg(test)]
#[allow(clippy::unwrap_used)]
mod tests {
    use super::*;

    fn folder(name: &str) -> std::path::PathBuf {
        let dir = std::env::temp_dir().join(format!("studio-prefs-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        dir
    }

    /// A window's place that does not fit is left out alone, and a key an older studio kept (`viewTool`) is passed over:
    /// every other setting still reads, and the
    /// next save goes on.
    #[test]
    fn a_window_place_that_does_not_fit_leaves_the_rest_readable() {
        let dir = folder("window-misfit");
        let read = |window: &str| {
            let text = format!(
                r#"{{"formatVersion":1,"tableAutoSave":true,"oldClientDir":"C:\\g","viewTool":7,"window":{window}}}"#
            );
            std::fs::write(dir.join(PREFS_FILE), text).unwrap();
            load(&dir).unwrap()
        };
        for bad in [
            r#"{"x":0,"y":0,"width":5000000000,"height":900}"#,
            r#"{"x":0,"y":0,"width":-5,"height":900}"#,
            r#"{"x":0,"y":0,"width":"wide","height":900}"#,
            r#"{"x":1.5,"y":0,"width":1200,"height":900}"#,
            r#"{"x":0}"#,
            r#""here""#,
            "[1,2]",
            "null",
        ] {
            let prefs = read(bad);
            assert_eq!(prefs.window, None, "{bad}");
            assert!(
                prefs.table_auto_save && prefs.old_client_dir.is_some(),
                "{bad}"
            );
            assert!(update(&dir, |p| p.table_auto_save = false).is_ok(), "{bad}");
        }
        let good = read(r#"{"x":-2147483648,"y":7,"width":4294967295,"height":900,"later":1}"#);
        let place = good.window.unwrap();
        assert_eq!(
            (place.x, place.width, place.maximized),
            (i32::MIN, u32::MAX, false)
        );
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// The recipe library reads; a recipe that does not read or check is left out alone, the rest kept.
    #[test]
    fn sah_recipes_read_and_a_bad_one_is_kept_off_and_reported() {
        let good = r#"{"doc":{"format":"sah-recipe","version":1,"name":"r","layers":[{"kind":"reverse"}]},"source":"made here","roles":{}}"#;
        let bad_version =
            r#"{"doc":{"format":"sah-recipe","version":9,"layers":[{"kind":"reverse"}]}}"#;
        let bad_shape = r#"{"doc":{"format":"sah-recipe","version":1,"layers":[{"kind":"nope"}]}}"#;
        let prefs: Prefs = serde_json::from_str(&format!(
            r#"{{"formatVersion":1,"sahRecipes":[{good},{bad_version},{bad_shape}]}}"#
        ))
        .unwrap();
        assert_eq!(prefs.sah_recipes.len(), 3);
        assert!(prefs.sah_recipes[0].enabled, "enabled unless stated");
        for bad in &prefs.sah_recipes[1..] {
            assert!(!bad.enabled && bad.unread.is_some() && !bad.problem.is_empty());
        }
        // Saved again, the unreadable ones are written as they were.
        let out: Value = serde_json::to_value(&prefs).unwrap();
        assert_eq!(
            out["sahRecipes"][1],
            serde_json::from_str::<Value>(bad_version).unwrap()
        );
        let again: Prefs = serde_json::from_str(&serde_json::to_string(&prefs).unwrap()).unwrap();
        assert_eq!(again, prefs);
    }

    /// A readable recipe that carries `unread` or `problem` on the disk is read as itself, without them, and saved so.
    #[test]
    fn a_readable_recipe_drops_unread_marks_it_carries() {
        let entry = r#"{"doc":{"format":"sah-recipe","version":1,"name":"r","layers":[{"kind":"reverse"}]},"unread":{"x":1},"unreadId":"ab","problem":"old"}"#;
        let prefs: Prefs =
            serde_json::from_str(&format!(r#"{{"formatVersion":1,"sahRecipes":[{entry}]}}"#))
                .unwrap();
        let e = &prefs.sah_recipes[0];
        assert!(e.unread.is_none() && e.unread_id.is_none() && e.problem.is_empty());
        assert_eq!(e.doc.name, "r");
        let out: Value = serde_json::to_value(&prefs).unwrap();
        assert_eq!(out["sahRecipes"][0]["doc"]["name"], "r");
        assert!(out["sahRecipes"][0].get("unread").is_none());
    }

    #[test]
    fn data_sah_keys_read_as_bare_paths_and_with_a_stated_layout() {
        let prefs: Prefs = serde_json::from_str(
            r#"{"formatVersion":1,"sahKeys":["C:\\a.key",{"path":"C:\\b.key","layout":{"mode":"cbc","kdf":{"kind":"sha256","len":32},"header":16,"iv":{"kind":"at","pos":{"at":0}},"padded":true}}]}"#,
        )
        .unwrap();
        assert_eq!(prefs.sah_keys[0].layout, None);
        let layout = prefs.sah_keys[1].layout.clone().unwrap();
        assert_eq!(layout.header, 16);
        assert!(layout.check().is_ok());
        // Written as entries, and read back the same.
        let again: Prefs = serde_json::from_str(&serde_json::to_string(&prefs).unwrap()).unwrap();
        assert_eq!(again.sah_keys, prefs.sah_keys);
        // A layout that does not read leaves the key, found by itself, and the rest of the preferences.
        let odd: Prefs =
            serde_json::from_str(r#"{"formatVersion":1,"liveGamePc":false,"sahKeys":[{"path":"C:\\c.key","layout":{"mode":"xts"}}]}"#).unwrap();
        assert_eq!(odd.sah_keys[0].layout, None);
        assert!(!odd.live_game_pc);
    }

    #[test]
    fn a_missing_file_means_auto_save_off() {
        let dir = folder("missing");
        let p = load(&dir).unwrap();
        assert_eq!((p.format_version, p.table_auto_save), (1, false));
    }
    /// "This PC runs the live game" starts on, also in a file written before it, and is kept once switched.
    #[test]
    fn the_live_game_setting_starts_on_and_is_kept_with_unknown_fields() {
        let dir = folder("live");
        assert!(load(&dir).unwrap().live_game_pc, "no file");
        std::fs::write(
            dir.join(PREFS_FILE),
            r#"{"formatVersion":1,"tableAutoSave":true,"theme":"dark"}"#,
        )
        .unwrap();
        assert!(load(&dir).unwrap().live_game_pc, "a file without it");
        update(&dir, |p| p.live_game_pc = false).unwrap();
        update(&dir, |p| p.table_auto_save = false).unwrap();
        let v: Value =
            serde_json::from_str(&std::fs::read_to_string(dir.join(PREFS_FILE)).unwrap()).unwrap();
        assert_eq!(
            (&v["liveGamePc"], &v["theme"], &v["tableAutoSave"]),
            (
                &Value::Bool(false),
                &Value::from("dark"),
                &Value::Bool(false)
            )
        );
        assert!(!load(&dir).unwrap().live_game_pc);
        update(&dir, |p| p.live_game_pc = true).unwrap();
        assert!(load(&dir).unwrap().live_game_pc);
    }
    #[test]
    fn the_window_place_is_kept_beside_older_settings() {
        let dir = folder("window");
        std::fs::write(
            dir.join(PREFS_FILE),
            r#"{"formatVersion":1,"tableAutoSave":true,"theme":"dark"}"#,
        )
        .unwrap();
        assert_eq!(load(&dir).unwrap().window, None, "a file without it");
        let place: crate::window_place::Place =
            serde_json::from_str(r#"{"x":-1900,"y":5,"width":1200,"height":700}"#).unwrap();
        update(&dir, |p| p.window = Some(place)).unwrap();
        let p = load(&dir).unwrap();
        assert_eq!((p.window, p.table_auto_save), (Some(place), true));
        assert_eq!(p.extra["theme"], "dark");
    }

    #[test]
    fn the_file_association_is_off_by_default() {
        // No file, a file without the field, and the defaults all mean off.
        assert!(!Prefs::default().associate);
        assert!(!load(&folder("associate-missing")).unwrap().associate);
        let dir = folder("associate-absent");
        std::fs::write(dir.join(PREFS_FILE), r#"{"formatVersion":1}"#).unwrap();
        assert!(!load(&dir).unwrap().associate);
        // Off is not written at all; on is.
        let v = serde_json::to_value(Prefs::default()).unwrap();
        assert!(v.get("associate").is_none(), "{v}");
        update_with(&dir, |p| {
            p.associate = true;
            Ok(())
        })
        .unwrap();
        assert!(load(&dir).unwrap().associate);
        // A refusal inside the change writes nothing.
        let e = update_with(&dir, |p| {
            p.associate = false;
            Err(CommandError::new("io", "refused"))
        })
        .unwrap_err();
        assert_eq!(e.message, "refused");
        assert!(load(&dir).unwrap().associate);
    }
    #[test]
    fn update_then_load_keeps_unknown_fields() {
        let dir = folder("keeps");
        std::fs::write(
            dir.join(PREFS_FILE),
            r#"{"formatVersion":1,"theme":"dark"}"#,
        )
        .unwrap();
        update(&dir, |p| p.table_auto_save = true).unwrap();
        let v: Value =
            serde_json::from_str(&std::fs::read_to_string(dir.join(PREFS_FILE)).unwrap()).unwrap();
        assert_eq!(v["theme"], "dark");
        assert_eq!(v["tableAutoSave"], true);
        assert!(load(&dir).unwrap().table_auto_save);
    }
    #[test]
    fn update_creates_the_folder() {
        let dir = folder("creates").join("nested");
        update(&dir, |p| p.table_auto_save = true).unwrap();
        assert!(load(&dir).unwrap().table_auto_save);
    }
    #[test]
    fn a_corrupt_file_is_refused_and_left_as_it_is() {
        let dir = folder("corrupt");
        std::fs::write(dir.join(PREFS_FILE), "{nope").unwrap();
        let e = load(&dir).unwrap_err();
        assert!(e.message.contains("it is left as it is"), "{}", e.message);
        assert!(update(&dir, |p| p.table_auto_save = true).is_err());
        assert_eq!(
            std::fs::read_to_string(dir.join(PREFS_FILE)).unwrap(),
            "{nope"
        );
    }
    #[test]
    fn a_newer_file_is_read_but_never_written() {
        let dir = folder("newer");
        let text = r#"{"formatVersion":2,"tableAutoSave":true}"#;
        std::fs::write(dir.join(PREFS_FILE), text).unwrap();
        assert!(load(&dir).unwrap().table_auto_save);
        assert!(update(&dir, |p| p.table_auto_save = false).is_err());
        assert_eq!(std::fs::read_to_string(dir.join(PREFS_FILE)).unwrap(), text);
    }
}
