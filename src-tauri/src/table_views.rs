//! Saved table views: one `table-views.json` in the project folder. A view's layout is opaque here (the frontend owns
//! its shape). A file from a newer studio or one that does not parse is read when it can be and never written over;
//! unknown fields are kept; writes are atomic.

use std::collections::BTreeMap;
use std::path::Path;
use std::sync::Mutex;

use serde::{Deserialize, Serialize};
use serde_json::{Map, Value};

use crate::error::{CommandError, CommandResult};
use crate::versioned_file;

pub const VIEWS_FILE: &str = "table-views.json";
pub const VIEWS_VERSION: u32 = 1;
pub const MAX_VIEWS: usize = 200;
const MAX_FILE: u64 = 8 * 1024 * 1024;
const MAX_LAYOUT: usize = 64 * 1024;
const MAX_NAME: usize = 80;
const MAX_KEY: usize = 256;
const MAX_ID: usize = 64;
const BUILTIN: &str = "builtin:";

/// One writer at a time across the app, so two commands cannot read the same file and overwrite each other.
static WRITE: Mutex<()> = Mutex::new(());

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SavedView {
    pub id: String,
    pub name: String,
    pub layout: Map<String, Value>,
    #[serde(flatten)]
    pub extra: Map<String, Value>,
}

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SchemaViews {
    #[serde(default)]
    pub active: Option<String>,
    #[serde(default)]
    pub views: Vec<SavedView>,
    #[serde(flatten)]
    pub extra: Map<String, Value>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ViewsFile {
    pub version: u32,
    #[serde(default)]
    pub tables: BTreeMap<String, SchemaViews>,
    #[serde(flatten)]
    pub extra: Map<String, Value>,
}

impl Default for ViewsFile {
    fn default() -> Self {
        Self {
            version: VIEWS_VERSION,
            tables: BTreeMap::new(),
            extra: Map::new(),
        }
    }
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ViewsOf {
    pub active: Option<String>,
    pub views: Vec<SavedView>,
    pub read_only: Option<String>,
}

fn invalid(message: impl Into<String>) -> CommandError {
    CommandError::new("invalid_data", message)
}

/// A missing file is no views; a file over the size limit or that does not parse is an error.
pub fn load(dir: &Path) -> CommandResult<ViewsFile> {
    versioned_file::load(dir, VIEWS_FILE, MAX_FILE)
}

fn newer_message(version: u32) -> String {
    format!(
        "{VIEWS_FILE} is from a newer studio (format {version}); views are shown but not saved until the studio is updated"
    )
}

pub fn views_of(dir: Option<&Path>, key: &str) -> ViewsOf {
    let none = |read_only: String| ViewsOf {
        active: None,
        views: Vec::new(),
        read_only: Some(read_only),
    };
    let Some(dir) = dir else {
        return none("Open a project to save views".into());
    };
    match load(dir) {
        Ok(file) => {
            let schema = file.tables.get(key).cloned().unwrap_or_default();
            ViewsOf {
                active: schema.active,
                views: schema.views,
                read_only: (file.version > VIEWS_VERSION).then(|| newer_message(file.version)),
            }
        }
        Err(e) => none(format!(
            "{}; views are not saved until it is fixed or removed",
            e.message
        )),
    }
}

/// Load (refusing a newer or unreadable file, which stays untouched), apply `f`, write atomically.
pub fn update(
    dir: &Path,
    f: impl FnOnce(&mut ViewsFile) -> CommandResult<()>,
) -> CommandResult<ViewsFile> {
    versioned_file::update(
        dir,
        VIEWS_FILE,
        MAX_FILE,
        &WRITE,
        |v: &ViewsFile| v.version,
        VIEWS_VERSION,
        f,
    )
}

fn check_key(key: &str) -> CommandResult<()> {
    if key.is_empty() || key.chars().count() > MAX_KEY {
        return Err(invalid("a table key must be 1 to 256 characters"));
    }
    Ok(())
}

pub fn put(file: &mut ViewsFile, key: &str, mut view: SavedView) -> CommandResult<()> {
    check_key(key)?;
    if view.id.is_empty() || view.id.chars().count() > MAX_ID || view.id.starts_with(BUILTIN) {
        return Err(invalid(
            "a view id must be 1 to 64 characters and not start with \"builtin:\"",
        ));
    }
    view.name = view.name.trim().to_string();
    if view.name.is_empty() || view.name.chars().count() > MAX_NAME {
        return Err(invalid("a view name must be 1 to 80 characters"));
    }
    if serde_json::to_vec(&view.layout)?.len() > MAX_LAYOUT {
        return Err(invalid("a view's layout is too large to save"));
    }
    let schema = file.tables.entry(key.to_string()).or_default();
    match schema.views.iter().position(|v| v.id == view.id) {
        Some(i) => {
            let stored = &mut schema.views[i];
            for (k, v) in std::mem::take(&mut stored.extra) {
                view.extra.entry(k).or_insert(v);
            }
            *stored = view;
        }
        None if schema.views.len() >= MAX_VIEWS => {
            return Err(invalid(format!(
                "a table can keep at most {MAX_VIEWS} saved views"
            )));
        }
        None => schema.views.push(view),
    }
    Ok(())
}

pub fn remove(file: &mut ViewsFile, key: &str, id: &str) -> CommandResult<()> {
    check_key(key)?;
    if let Some(schema) = file.tables.get_mut(key) {
        schema.views.retain(|v| v.id != id);
        if schema.active.as_deref() == Some(id) {
            schema.active = None;
        }
    }
    Ok(())
}

pub fn set_active(file: &mut ViewsFile, key: &str, id: Option<String>) -> CommandResult<()> {
    check_key(key)?;
    if let Some(id) = &id {
        let known = file
            .tables
            .get(key)
            .is_some_and(|s| s.views.iter().any(|v| &v.id == id));
        if !known && !id.starts_with(BUILTIN) {
            return Err(invalid("that view is not saved for this table"));
        }
    }
    file.tables.entry(key.to_string()).or_default().active = id;
    Ok(())
}

#[cfg(test)]
#[allow(clippy::unwrap_used)]
mod tests {
    use super::*;

    fn view(id: &str, name: &str) -> SavedView {
        SavedView {
            id: id.into(),
            name: name.into(),
            layout: Map::new(),
            extra: Map::new(),
        }
    }

    #[test]
    fn missing_file_reads_as_no_views() {
        let dir = tempfile::tempdir().unwrap();
        let of = views_of(Some(dir.path()), "ITEM:items");
        assert!(of.views.is_empty() && of.active.is_none() && of.read_only.is_none());
        assert!(views_of(None, "ITEM:items").read_only.is_some());
    }
    #[test]
    fn put_then_load_keeps_unknown_fields() {
        let dir = tempfile::tempdir().unwrap();
        std::fs::write(dir.path().join(VIEWS_FILE), r#"{"version":1,"future":true,"tables":{"ITEM:items":{"pinnedViews":["v1"],"views":[{"id":"v1","name":"Mine","layout":{"tileSize":3}}]}}}"#).unwrap();
        update(dir.path(), |f| put(f, "ITEM:items", view("v2", "Two"))).unwrap();
        let v: serde_json::Value =
            serde_json::from_str(&std::fs::read_to_string(dir.path().join(VIEWS_FILE)).unwrap())
                .unwrap();
        assert_eq!(v["future"], true);
        assert_eq!(v["tables"]["ITEM:items"]["pinnedViews"][0], "v1");
        assert_eq!(
            v["tables"]["ITEM:items"]["views"][0]["layout"]["tileSize"],
            3
        );
        assert_eq!(v["tables"]["ITEM:items"]["views"][1]["id"], "v2");
    }
    #[test]
    fn put_replaces_a_view_with_the_same_id() {
        let mut f = ViewsFile::default();
        let mut first = view("v1", "One");
        first.extra.insert("color".into(), "gold".into());
        put(&mut f, "K", first).unwrap();
        put(&mut f, "K", view("v1", "Renamed")).unwrap();
        let views = &f.tables["K"].views;
        assert_eq!((views.len(), views[0].name.as_str()), (1, "Renamed"));
        assert_eq!(views[0].extra["color"], "gold");
    }
    #[test]
    fn remove_clears_the_active_view() {
        let mut f = ViewsFile::default();
        put(&mut f, "K", view("v1", "One")).unwrap();
        set_active(&mut f, "K", Some("v1".into())).unwrap();
        remove(&mut f, "K", "v1").unwrap();
        assert!(f.tables["K"].active.is_none() && f.tables["K"].views.is_empty());
    }
    #[test]
    fn set_active_accepts_builtins_and_known_ids() {
        let mut f = ViewsFile::default();
        assert!(set_active(&mut f, "K", Some("builtin:all".into())).is_ok());
        assert!(set_active(&mut f, "K", Some("v9".into())).is_err());
    }
    #[test]
    fn a_newer_file_is_read_but_never_written() {
        let dir = tempfile::tempdir().unwrap();
        let text = r#"{"version":2,"tables":{"ITEM:items":{"views":[{"id":"v1","name":"Mine","layout":{}}]}}}"#;
        std::fs::write(dir.path().join(VIEWS_FILE), text).unwrap();
        let of = views_of(Some(dir.path()), "ITEM:items");
        assert_eq!(of.views.len(), 1);
        assert!(of.read_only.as_deref().is_some_and(|r| r.contains("newer")));
        assert!(update(dir.path(), |f| set_active(f, "ITEM:items", None)).is_err());
        assert_eq!(
            std::fs::read_to_string(dir.path().join(VIEWS_FILE)).unwrap(),
            text
        );
    }
    #[test]
    fn update_refuses_a_corrupt_file_and_leaves_it() {
        let dir = tempfile::tempdir().unwrap();
        std::fs::write(dir.path().join(VIEWS_FILE), "{not json").unwrap();
        assert!(views_of(Some(dir.path()), "K").read_only.is_some());
        assert!(update(dir.path(), |f| put(f, "K", view("v1", "One"))).is_err());
        assert_eq!(
            std::fs::read_to_string(dir.path().join(VIEWS_FILE)).unwrap(),
            "{not json"
        );
    }
    #[test]
    fn put_refuses_bad_views() {
        let mut f = ViewsFile::default();
        assert!(put(&mut f, "K", view("v1", " ")).is_err());
        assert!(put(&mut f, "K", view("builtin:all", "Mine")).is_err());
        assert!(put(&mut f, "K", view("v1", &"n".repeat(81))).is_err());
        assert!(put(&mut f, "", view("v1", "V")).is_err());
        let mut big = view("v1", "Big");
        big.layout.insert("x".into(), "y".repeat(70_000).into());
        assert!(put(&mut f, "K", big).is_err());
        for i in 0..MAX_VIEWS {
            put(&mut f, "K", view(&format!("v{i}"), "V")).unwrap();
        }
        assert!(put(&mut f, "K", view("extra", "V")).is_err());
    }
}
