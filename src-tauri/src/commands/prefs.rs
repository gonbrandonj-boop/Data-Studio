//! Studio preference commands, on the settings folder (`%APPDATA%\<app identifier>`).

use crate::commands::project::blocking;
use crate::error::CommandResult;
use studio_formats::archive::spk::SpkKeys;
use studio_formats::sah::SahKey;
use studio_formats::sah::encryption::doc::RecipeDoc;

use crate::error::CommandError;
use crate::prefs::{self, Prefs, PrefsView, SahKeyEntry, SahRecipeEntry};

#[tauri::command]
pub async fn prefs_get() -> CommandResult<PrefsView> {
    blocking(|| prefs::load(&prefs::config_dir()?).map(PrefsView)).await
}

#[tauri::command]
pub async fn prefs_set_table_auto_save(on: bool) -> CommandResult<PrefsView> {
    blocking(move || {
        prefs::update(&prefs::config_dir()?, |p| p.table_auto_save = on).map(PrefsView)
    })
    .await
}

/// Whether this PC runs a live game server: while it does, every save into a server's folder is refused here.
#[tauri::command]
pub async fn prefs_set_live_game_pc(on: bool) -> CommandResult<PrefsView> {
    blocking(move || prefs::update(&prefs::config_dir()?, |p| p.live_game_pc = on).map(PrefsView))
        .await
}

/// The history memory, in megabytes: what a map's saves may hold so Undo can step back over them. 0 keeps none.
/// Refused, with nothing saved, past the most the studio takes.
#[tauri::command]
pub async fn prefs_set_history_mb(mb: u32) -> CommandResult<PrefsView> {
    use crate::legacy::map_edit::steps::MOST_MB;
    blocking(move || {
        if mb > MOST_MB {
            return Err(CommandError::new(
                "invalid_input",
                format!("The history memory is at most {MOST_MB} MB"),
            ));
        }
        let set = prefs::update(&prefs::config_dir()?, |p| p.history_mb = Some(mb))?;
        // In force at once: with less room, the oldest saves kept go now, and Undo stops there.
        crate::legacy::map_edit::steps::fit(mb);
        Ok(PrefsView(set))
    })
    .await
}

/// The most data.sah key files kept.
const MAX_SAH_KEYS: usize = 32;

/// The data.sah key files encrypted old clients open with, each with the layout the user stated (or none): each file
/// is read and each layout checked first, and one that is not a key, or a layout that cannot be, is refused with
/// nothing saved.
#[tauri::command]
pub async fn prefs_set_sah_keys(keys: Vec<SahKeyEntry>) -> CommandResult<PrefsView> {
    blocking(move || {
        let refused = |why: String| Err(crate::error::CommandError::new("invalid_input", why));
        if keys.len() > MAX_SAH_KEYS {
            return refused(format!("At most {MAX_SAH_KEYS} data.sah keys are kept"));
        }
        let mut kept: Vec<SahKeyEntry> = Vec::new();
        for entry in keys {
            // A relative path would be read against wherever the studio runs, not the file checked here.
            if !entry.path.is_absolute() {
                return refused(format!(
                    "{}: a data.sah key file is named by its full path",
                    entry.path.display()
                ));
            }
            sah_key(&entry)?;
            if !kept.iter().any(|k| k.path == entry.path) {
                kept.push(entry);
            }
        }
        prefs::update(&prefs::config_dir()?, |p| p.sah_keys = kept).map(PrefsView)
    })
    .await
}

/// The key file a private server's `data.spk` opens with, or none to forget it: the file is read and checked first,
/// and one that is not a `data.spk` key file is refused with nothing saved. Only the path is kept.
#[tauri::command]
pub async fn prefs_set_spk_key(path: Option<std::path::PathBuf>) -> CommandResult<PrefsView> {
    blocking(move || {
        if let Some(path) = &path {
            // A relative path would be read against wherever the studio runs, not the file checked here.
            if !path.is_absolute() {
                return Err(CommandError::new(
                    "invalid_input",
                    format!(
                        "{}: a data.spk key file is named by its full path",
                        path.display()
                    ),
                ));
            }
            SpkKeys::read_file(path)?;
        }
        prefs::update(&prefs::config_dir()?, |p| p.spk_key = path).map(PrefsView)
    })
    .await
}

/// The key sets a `data.spk` is tried with, in order: the key file saved in the preferences (a private server's), when
/// one is set, then the official client's built-in keys. A saved file that no longer reads as a key file is refused
/// with the reader's words, rather than passed over.
pub(crate) fn spk_key_sets() -> CommandResult<Vec<SpkKeys>> {
    let prefs = prefs::load(&prefs::config_dir()?)?;
    spk_key_sets_of(&prefs)
}

pub(crate) fn spk_key_sets_of(prefs: &Prefs) -> CommandResult<Vec<SpkKeys>> {
    let mut sets = Vec::with_capacity(2);
    if let Some(path) = prefs.spk_key.as_deref() {
        // A hand-edited preferences file is held to the rule the Keys dialog keeps: a full path.
        if !path.is_absolute() {
            return Err(CommandError::new(
                "key",
                format!(
                    "{}: the data.spk key file is named by its full path; set it again under Keys",
                    path.display()
                ),
            ));
        }
        sets.push(SpkKeys::read_file(path)?);
    }
    sets.push(SpkKeys::built_in());
    Ok(sets)
}

/// The key of a saved entry: its file read, with the layout the user stated.
fn sah_key(entry: &SahKeyEntry) -> studio_formats::Result<studio_formats::sah::SahKey> {
    let key = studio_formats::sah::envelope::read_key_file(&entry.path)?;
    match &entry.layout {
        Some(layout) => key.with_layout(layout.clone()),
        None => Ok(key),
    }
}

/// The keys of the data.sah key files saved in the preferences, for opening an old client, then one per enabled
/// library recipe and binding. A file that no longer reads is left out: the client then opens with the others, or is
/// refused for its key.
pub(crate) fn sah_keys() -> Vec<SahKey> {
    let Ok(prefs) = prefs::config_dir().and_then(|dir| prefs::load(&dir)) else {
        return Vec::new();
    };
    keys_of(&prefs)
}

pub(crate) fn keys_of(prefs: &Prefs) -> Vec<SahKey> {
    let mut keys: Vec<SahKey> = prefs
        .sah_keys
        .iter()
        .filter_map(|entry| match sah_key(entry) {
            Ok(key) => Some(key),
            Err(e) => {
                tracing::warn!("a data.sah key file did not read: {e}");
                None
            }
        })
        .collect();
    for entry in prefs
        .sah_recipes
        .iter()
        .filter(|e| e.enabled && e.unread.is_none())
    {
        for roles in bindings(entry) {
            match SahKey::with_recipe(entry.doc.clone(), roles) {
                Ok(key) => keys.push(
                    key.with_scripts(entry.scripts)
                        .with_key_writes(entry.key_writes),
                ),
                Err(e) => tracing::warn!("a data.sah recipe could not be used: {e}"),
            }
        }
    }
    keys
}

/// The role files of a library recipe, read: its own bindings only (a recipe is never tried with a key file it was
/// not bound to). A file that does not read leaves the binding out.
fn bindings(entry: &SahRecipeEntry) -> Vec<Vec<(String, Vec<u8>)>> {
    let names = entry.doc.role_names();
    let read: Option<Vec<(String, Vec<u8>)>> = names
        .into_iter()
        .map(|n| {
            entry
                .roles
                .get(&n)
                .and_then(|p| role_bytes(p))
                .map(|b| (n, b))
        })
        .collect();
    read.into_iter().collect()
}

/// A role's key file, read up to 1 MiB (its recipe says how its bytes read, [`studio_formats::sah::encryption::doc::RoleForm`]).
fn role_bytes(path: &std::path::Path) -> Option<Vec<u8>> {
    use std::io::Read as _;
    let mut raw = Vec::new();
    let read = std::fs::File::open(path).and_then(|f| f.take((1 << 20) + 1).read_to_end(&mut raw));
    if read.is_err() || raw.len() > 1 << 20 {
        tracing::warn!(
            "a data.sah recipe's key file did not read or is over 1 MiB, so it is left out"
        );
        return None;
    }
    Some(raw)
}

/// The most recipes the library keeps.
const MAX_SAH_RECIPES: usize = 64;

/// The recipe library: each recipe checked and each binding a full path to a role the recipe has; any that is not is
/// refused with nothing saved. An entry that did not read comes back as the window was sent it and is kept as the file
/// holds it; one the file does not hold is refused.
#[tauri::command]
pub async fn prefs_set_sah_recipes(recipes: Vec<SahRecipeEntry>) -> CommandResult<PrefsView> {
    blocking(move || {
        let refused = |why: String| Err(CommandError::new("invalid_input", why));
        if recipes.len() > MAX_SAH_RECIPES {
            return refused(format!("At most {MAX_SAH_RECIPES} recipes are kept"));
        }
        for (i, r) in recipes.iter().enumerate() {
            let at = format!("Recipe {}", i + 1);
            // An unread entry is kept as it was and never used.
            if r.unread.is_some() || r.unread_id.is_some() {
                continue;
            }
            if let Err(why) = r.doc.check() {
                return refused(format!("{at}: {why}"));
            }
            let names = r.doc.role_names();
            for (role, path) in &r.roles {
                if !names.contains(role) {
                    return refused(format!(
                        "{at}: it has no role {:?}",
                        role.chars().take(40).collect::<String>()
                    ));
                }
                if !path.is_absolute() {
                    return refused(format!("{at}: a key file is named by its full path"));
                }
            }
        }
        prefs::update_with(&prefs::config_dir()?, |p| replace_recipes(p, recipes)).map(PrefsView)
    })
    .await
}

/// `recipes` in place of the library's; an unread one must be one the preferences hold, as they hold it.
fn replace_recipes(p: &mut Prefs, recipes: Vec<SahRecipeEntry>) -> CommandResult<()> {
    let forged = || {
        CommandError::new(
            "invalid_input",
            "An unreadable recipe is kept only as the preferences hold it: open the Keys dialog again",
        )
    };
    let mut kept = Vec::with_capacity(recipes.len());
    for r in recipes {
        if r.unread.is_none() && r.unread_id.is_none() {
            kept.push(r);
            continue;
        }
        // Matched by the name made when the file was read, and kept as the file holds it.
        let held = r
            .unread_id
            .as_ref()
            .and_then(|id| {
                p.sah_recipes
                    .iter()
                    .find(|e| e.unread_id.as_ref() == Some(id))
            })
            .ok_or_else(forged)?;
        kept.push(held.clone());
    }
    p.sah_recipes = kept;
    Ok(())
}

/// The recipe in a recipe file, checked ([`RecipeDoc::from_json`]): to add to the library.
#[tauri::command]
pub async fn sah_recipe_read(path: std::path::PathBuf) -> CommandResult<RecipeDoc> {
    blocking(move || {
        let bad = |why: String| CommandError::new("invalid_input", why);
        let len = std::fs::metadata(&path)
            .map_err(|e| bad(format!("The recipe file did not read: {e}")))?
            .len();
        if len > studio_formats::sah::encryption::doc::MAX_FILE as u64 {
            return Err(bad("A recipe file is at most 1 MiB".into()));
        }
        let bytes =
            std::fs::read(&path).map_err(|e| bad(format!("The recipe file did not read: {e}")))?;
        RecipeDoc::from_json(&bytes).map_err(bad)
    })
    .await
}

/// `doc` written to a recipe file, to share: the recipe only, never the key files bound to it. Gives its notes for
/// export ([`RecipeDoc::export_notes`]): any literal a key or an xor pattern is made from goes out in clear with it.
#[tauri::command]
pub async fn sah_recipe_write(
    path: std::path::PathBuf,
    doc: RecipeDoc,
) -> CommandResult<Vec<String>> {
    blocking(move || write_recipe(&path, &doc)).await
}

fn write_recipe(path: &std::path::Path, doc: &RecipeDoc) -> CommandResult<Vec<String>> {
    doc.check()
        .map_err(|why| CommandError::new("invalid_input", why))?;
    // Only a .json file, and only over a recipe file: no other file is ever replaced.
    crate::commands::sah_owner::json_target(path, "recipe", |b| RecipeDoc::from_json(b).is_ok())?;
    let json = doc
        .to_json()
        .map_err(|why| CommandError::new("internal", why))?;
    // Into a file beside it first, then in its place: an existing recipe file is never left half written.
    crate::commands::working::write_atomic(path, json.as_bytes()).map_err(|e| {
        CommandError::new("io", format!("The recipe was not written: {}", e.message))
    })?;
    Ok(doc.export_notes())
}

/// What can be told of a data.sah no key opens: its structure, and, given its index in plain form, what an xor or a
/// stream cipher did to it ([`studio_formats::sah::encryption::help`]). Nothing of either file but counts and offsets.
#[tauri::command]
pub async fn sah_help(
    path: std::path::PathBuf,
    plain: Option<std::path::PathBuf>,
) -> CommandResult<Vec<String>> {
    blocking(move || {
        use studio_formats::sah::encryption::help;
        const MAX_SAH: u64 = 64 << 20;
        let read = |p: &std::path::Path| -> CommandResult<Vec<u8>> {
            let bad = |why: String| CommandError::new("invalid_input", why);
            let len = std::fs::metadata(p)
                .map_err(|e| bad(format!("{}: {e}", p.display())))?
                .len();
            if len > MAX_SAH {
                return Err(bad(format!("{}: over 64 MiB, not an index", p.display())));
            }
            std::fs::read(p).map_err(|e| bad(format!("{}: {e}", p.display())))
        };
        let file = read(&path)?;
        let mut words = help::hints(&file).words;
        if let Some(plain) = plain {
            let plain = read(&plain)?;
            match help::compare(&file, &plain) {
                Some(c) => words.extend(c.words),
                None => words.push("its plain form is too short to compare".into()),
            }
        }
        let keys = sah_keys();
        if let Err(e) = studio_formats::sah::Sah::parse_with_keys(&file, &keys) {
            words.push(format!(
                "with the {} keys and recipes here: {e}",
                keys.len()
            ));
        } else {
            words.push("it opens with the keys and recipes here".into());
        }
        Ok(words)
    })
    .await
}

#[cfg(test)]
#[allow(clippy::unwrap_used, clippy::expect_used)]
mod tests {
    use super::*;
    use studio_formats::sah::encryption::doc::{Layer, Role, RoleForm};

    /// With no key file set, a data.spk is tried with the built-in keys alone; a set file is tried first, and the path
    /// (never the keys) goes through the preferences file and back; a set file that no longer reads, or a relative
    /// path, is refused rather than passed over.
    #[test]
    fn a_spk_is_tried_with_the_users_key_file_then_the_built_in_keys() {
        assert_eq!(spk_key_sets_of(&Prefs::default()).unwrap().len(), 1);

        let dir = tempfile::tempdir().unwrap();
        let key = dir.path().join("spk.key");
        let made_up: Vec<u8> = (0..studio_formats::archive::spk::KEY_FILE_BYTES as u8).collect();
        std::fs::write(&key, hex::encode(&made_up)).unwrap();
        let prefs = Prefs {
            spk_key: Some(key.clone()),
            ..Prefs::default()
        };
        assert_eq!(spk_key_sets_of(&prefs).unwrap().len(), 2);
        let text = serde_json::to_string(&prefs).unwrap();
        assert!(text.contains("\"spkKey\""), "{text}");
        assert!(
            !text.contains(&hex::encode(&made_up)),
            "only the path is kept"
        );
        let again: Prefs = serde_json::from_str(&text).unwrap();
        assert_eq!(again.spk_key.as_deref(), Some(key.as_path()));

        std::fs::write(&key, b"not a key").unwrap();
        assert_eq!(spk_key_sets_of(&prefs).err().unwrap().code, "key");
        let relative = Prefs {
            spk_key: Some("spk.key".into()),
            ..Prefs::default()
        };
        assert_eq!(spk_key_sets_of(&relative).err().unwrap().code, "key");
    }

    #[test]
    fn an_exported_recipe_names_a_short_xor_pattern_and_writes_over_recipes_only() {
        let dir = tempfile::tempdir().unwrap();
        let doc = RecipeDoc::from_json(
            br#"{"format":"sah-recipe","version":1,"layers":[{"kind":"xor","with":{"from":"hex","hex":"01020304"}}]}"#,
        )
        .unwrap();
        let path = dir.path().join("r.json");
        let notes = write_recipe(&path, &doc).unwrap();
        assert!(notes.iter().any(|n| n.contains("xor pattern")), "{notes:?}");
        assert!(notes.iter().all(|n| !n.contains("01020304")));
        assert_eq!(
            RecipeDoc::from_json(&std::fs::read(&path).unwrap()).unwrap(),
            doc
        );
        let other = dir.path().join("other.json");
        std::fs::write(&other, b"not a recipe").unwrap();
        assert!(write_recipe(&other, &doc).is_err());
        assert_eq!(std::fs::read(&other).unwrap(), b"not a recipe");
        assert!(write_recipe(&dir.path().join("gone").join("r.json"), &doc).is_err());
    }

    fn entry(roles: Vec<Role>, bound: &[(&str, std::path::PathBuf)]) -> SahRecipeEntry {
        let mut doc: RecipeDoc =
            serde_json::from_str(r#"{"format":"sah-recipe","version":1,"layers":[]}"#).unwrap();
        doc.layers = vec![Layer::Reverse { bits: false }];
        doc.roles = roles;
        SahRecipeEntry {
            doc,
            enabled: true,
            source: String::new(),
            added: String::new(),
            roles: bound
                .iter()
                .map(|(r, p)| ((*r).to_string(), p.clone()))
                .collect(),
            unread: None,
            unread_id: None,
            problem: String::new(),
            scripts: false,
            key_writes: false,
        }
    }

    /// A recipe is tried with its bindings only; a disabled one, an unbound one, or one missing a binding, not at all.
    #[test]
    fn library_recipes_become_keys_with_their_bindings() {
        let dir = std::env::temp_dir().join(format!("studio-sah-recipes-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let (a, b) = (dir.join("a.key"), dir.join("b.key"));
        // Throwaway test keys, made here.
        std::fs::write(&a, "00112233445566778899aabbccddeeff").unwrap();
        std::fs::write(&b, "ffeeddccbbaa99887766554433221100").unwrap();
        let role = |n: &str| Role {
            name: n.into(),
            about: String::new(),
            form: RoleForm::Text,
        };
        let mut disabled = entry(Vec::new(), &[]);
        disabled.enabled = false;
        let prefs = Prefs {
            sah_keys: vec![
                SahKeyEntry {
                    path: a.clone(),
                    layout: None,
                },
                SahKeyEntry {
                    path: b.clone(),
                    layout: None,
                },
            ],
            sah_recipes: vec![
                entry(Vec::new(), &[("key", a.clone())]),
                entry(Vec::new(), &[]),
                entry(
                    vec![role("left"), role("right")],
                    &[("left", a.clone()), ("right", b.clone())],
                ),
                entry(vec![role("left"), role("right")], &[("left", a.clone())]),
                disabled,
            ],
            ..Prefs::default()
        };
        let keys = keys_of(&prefs);
        assert_eq!(keys.len(), 2 + 2);
        assert_eq!(keys.iter().filter(|k| k.recipe().is_some()).count(), 2);
        let _ = std::fs::remove_dir_all(&dir);
    }
    /// The window is sent an unreadable recipe whole (why, and what it held), sends it back as it came, and the file
    /// keeps it as it was; one the file does not hold is refused.
    #[test]
    fn an_unreadable_recipe_goes_to_the_window_whole_and_comes_back_kept() {
        let raw = serde_json::json!({"doc": {"format": "sah-recipe", "version": 9, "layers": []}, "enabled": true});
        let prefs: Prefs =
            serde_json::from_value(serde_json::json!({ "sahRecipes": [raw.clone()] })).unwrap();
        let sent = serde_json::to_value(PrefsView(prefs.clone())).unwrap();
        let entry = &sent["sahRecipes"][0];
        assert_eq!(entry["unread"], raw);
        assert!(entry["problem"].as_str().is_some_and(|p| !p.is_empty()));
        assert!(entry["doc"]["layers"].is_array());
        assert_eq!(entry["enabled"], false);
        // Back from the window as it came: kept, and written to the file as it was read.
        let back: Vec<SahRecipeEntry> = serde_json::from_value(sent["sahRecipes"].clone()).unwrap();
        let mut stored = prefs.clone();
        replace_recipes(&mut stored, back).unwrap();
        assert_eq!(serde_json::to_value(&stored).unwrap()["sahRecipes"][0], raw);
        // One the file never held is refused, by its name or with none.
        let mut forged: Vec<SahRecipeEntry> =
            serde_json::from_value(sent["sahRecipes"].clone()).unwrap();
        forged[0].unread_id = Some("00".into());
        assert!(replace_recipes(&mut prefs.clone(), forged.clone()).is_err());
        forged[0].unread_id = None;
        assert!(replace_recipes(&mut prefs.clone(), forged).is_err());
    }

    /// Numbers the window cannot keep as they were (`1.0`, an integer over 2^53) do not make a held entry look
    /// forged: it is matched by its name, and the file keeps what it held.
    #[test]
    fn an_unreadable_recipe_with_numbers_the_window_changes_is_kept() {
        let text = r#"{"doc":{"format":"sah-recipe","version":9,"layers":[]},"n":1.0,"big":9007199254740993}"#;
        let prefs: Prefs = serde_json::from_str(&format!(r#"{{"sahRecipes":[{text}]}}"#)).unwrap();
        let raw = prefs.sah_recipes[0].unread.clone().unwrap();
        let mut sent = serde_json::to_value(PrefsView(prefs.clone())).unwrap();
        // What JavaScript sends back: 1.0 as 1, the big integer rounded.
        sent["sahRecipes"][0]["unread"]["n"] = serde_json::json!(1);
        sent["sahRecipes"][0]["unread"]["big"] = serde_json::json!(9007199254740992_u64);
        let back: Vec<SahRecipeEntry> = serde_json::from_value(sent["sahRecipes"].clone()).unwrap();
        assert_ne!(back[0].unread.as_ref(), Some(&raw));
        let mut stored = prefs.clone();
        replace_recipes(&mut stored, back).unwrap();
        assert_eq!(serde_json::to_value(&stored).unwrap()["sahRecipes"][0], raw);
    }

    /// A recipe's scripts are off unless the user turned them on, and off is not written.
    #[test]
    fn scripts_are_off_unless_turned_on() {
        let raw = serde_json::json!({"doc": {"format": "sah-recipe", "version": 1, "layers": [{"kind": "reverse"}]}, "enabled": true});
        let e: SahRecipeEntry = serde_json::from_value(raw).unwrap();
        assert!(!e.scripts);
        assert!(serde_json::to_value(&e).unwrap().get("scripts").is_none());
        let on = SahRecipeEntry { scripts: true, ..e };
        assert_eq!(serde_json::to_value(&on).unwrap()["scripts"], true);
    }

    /// Key writes: absent in older preferences means off, off is not written, on goes through the file and back.
    #[test]
    fn key_writes_are_off_unless_turned_on_and_round_trip() {
        let raw = serde_json::json!({"sahRecipes": [{"doc": {"format": "sah-recipe", "version": 1, "layers": [{"kind": "reverse"}]}}]});
        let prefs: Prefs = serde_json::from_value(raw).unwrap();
        assert!(!prefs.sah_recipes[0].key_writes);
        let written = serde_json::to_value(&prefs).unwrap();
        assert!(written["sahRecipes"][0].get("keyWrites").is_none());
        let mut on = prefs;
        on.sah_recipes[0].key_writes = true;
        let written = serde_json::to_string(&on).unwrap();
        let back: Prefs = serde_json::from_str(&written).unwrap();
        assert!(back.sah_recipes[0].key_writes);
        assert_eq!(back, on);
    }

    /// The window is told what the engine says of each readable recipe; what it sends back is read without it.
    #[test]
    fn the_window_is_told_each_recipes_facts() {
        use studio_formats::sah::encryption::doc::KEY_WRITES;
        let layers = serde_json::json!([
            {"kind": "bytewise", "scheme": {"kind": "xor"}},
            {"kind": "script", "lang": "rhai", "roles": ["key"], "source": "fn decode(level) { output(archive_bytes(0, archive_len())); }"},
        ]);
        let prefs: Prefs = serde_json::from_value(serde_json::json!({"sahRecipes": [
            {"doc": {"format": "sah-recipe", "version": 1, "layers": layers}},
            {"doc": {"format": "sah-recipe", "version": 1, "layers": [{"kind": "reverse"}]}},
        ]}))
        .unwrap();
        let sent = serde_json::to_value(PrefsView(prefs.clone())).unwrap();
        let facts = &sent["sahRecipes"][0]["facts"];
        assert_eq!(facts["exposesKeys"], true);
        assert_eq!(facts["keyWritesWarning"], KEY_WRITES);
        assert_eq!(facts["scriptRoles"], serde_json::json!([["2", ["key"]]]));
        assert!(
            facts["notes"]
                .as_array()
                .unwrap()
                .iter()
                .any(|n| n.as_str().unwrap().contains(KEY_WRITES))
        );
        let plain = &sent["sahRecipes"][1]["facts"];
        assert_eq!(plain["exposesKeys"], false);
        assert_eq!(plain["keyWritesWarning"], "");
        // Never stored: the entries sent back read as they were.
        let back: Vec<SahRecipeEntry> = serde_json::from_value(sent["sahRecipes"].clone()).unwrap();
        assert_eq!(back, prefs.sah_recipes);
        assert!(
            serde_json::to_value(&prefs).unwrap()["sahRecipes"][0]
                .get("facts")
                .is_none()
        );
    }
    /// A recipe that does not read stays in the preferences when they are saved again, and says why.
    #[test]
    fn an_unreadable_recipe_is_kept_and_reported() {
        let raw = serde_json::json!({"doc": {"format": "sah-recipe", "version": 9, "layers": []}, "enabled": true});
        let prefs: Prefs =
            serde_json::from_value(serde_json::json!({ "sahRecipes": [raw.clone()] })).unwrap();
        assert_eq!(prefs.sah_recipes.len(), 1);
        let e = &prefs.sah_recipes[0];
        assert!(!e.enabled && e.unread.is_some() && !e.problem.is_empty());
        assert!(keys_of(&prefs).is_empty());
        let back = serde_json::to_value(&prefs).unwrap();
        assert_eq!(back["sahRecipes"][0], raw);
    }
}
