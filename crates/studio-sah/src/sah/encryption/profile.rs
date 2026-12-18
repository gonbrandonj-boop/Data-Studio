//! Key profiles: a named set of key files (by path and role), the recipes that use them (by path), an optional owner
//! fingerprint and notes. A profile names keys by path only: a field that could hold key bytes is refused.

use std::io::Read as _;
use std::path::{Path, PathBuf};

use schemars::JsonSchema;
use serde::{Deserialize, Serialize};
use zeroize::Zeroizing;

use super::SahKey;
use super::doc::RecipeDoc;
use super::owner::OwnerFingerprint;

pub const PROFILE_FORMAT: &str = "sah-key-profile";
pub const PROFILE_VERSION: u32 = 1;
const MAX_NAME: usize = 200;
const MAX_NOTES: usize = 16 << 10;
const MAX_PATH: usize = 1024;
const MAX_ITEMS: usize = 64;
/// The largest profile file and the largest key or recipe file a profile's paths are read from.
pub const MAX_PROFILE_FILE: u64 = 64 << 20;
const MAX_KEY_FILE: u64 = 1 << 20;
const MAX_RECIPE_FILE: u64 = 1 << 20;
/// Names a key's bytes go by: a field so named is refused, not dropped, so a profile never seems to hold them.
const KEY_FIELDS: [&str; 9] = [
    "key",
    "keyHex",
    "keyBase64",
    "hex",
    "base64",
    "bytes",
    "secret",
    "password",
    "material",
];

/// A key file, bound to a recipe role.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct KeyRef {
    /// The role its recipes give it (`key` unless said).
    #[serde(default = "key_role")]
    pub role: String,
    /// Its path: absolute, or relative to the profile file's folder.
    pub path: String,
}

fn key_role() -> String {
    "key".into()
}

/// A recipe file, by path (absolute, or relative to the profile file's folder).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct RecipeRef {
    pub path: String,
}

/// A named set of key files and the recipes that use them, with what the owner confirmed of the client.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct KeyProfile {
    /// Always `sah-key-profile`.
    pub format: String,
    /// Always 1.
    pub version: u32,
    pub name: String,
    #[serde(default)]
    pub keys: Vec<KeyRef>,
    #[serde(default)]
    pub recipes: Vec<RecipeRef>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub owner_fingerprint: Option<OwnerFingerprint>,
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub notes: String,
}

/// Whether `text` reads as key bytes written out rather than a path: 32 or more characters of hex or Base64 alone,
/// or a PEM block.
fn looks_like_key(text: &str) -> bool {
    let t = text.trim();
    let b64 = |c: char| c.is_ascii_alphanumeric() || matches!(c, '+' | '/' | '=' | '-' | '_');
    t.contains("-----BEGIN")
        || (t.len() >= 32
            && !t.contains(['.', '\\', ':'])
            && t.chars().all(b64)
            && !t.contains('/'))
        || (t.len() >= 32 && t.chars().all(|c| c.is_ascii_hexdigit()))
}

fn text_ok(text: &str, what: &str, max: usize) -> Result<(), String> {
    if text.len() > max || text.chars().any(char::is_control) {
        return Err(format!(
            "{what} is at most {max} bytes, with no control character"
        ));
    }
    Ok(())
}

impl KeyProfile {
    pub fn new(name: &str) -> Self {
        Self {
            format: PROFILE_FORMAT.into(),
            version: PROFILE_VERSION,
            name: name.into(),
            keys: Vec::new(),
            recipes: Vec::new(),
            owner_fingerprint: None,
            notes: String::new(),
        }
    }

    /// A profile file read and checked. A field that names key bytes is refused by name, never quoted.
    pub fn from_json(bytes: &[u8]) -> Result<Self, String> {
        let value: serde_json::Value =
            serde_json::from_slice(bytes).map_err(|_| "not a key profile: not JSON".to_string())?;
        if let Some(field) = key_field(&value) {
            return Err(format!(
                "a key profile names key files by path only: its field \"{field}\" would hold key bytes"
            ));
        }
        let profile: Self = serde_json::from_value(value).map_err(|e| {
            let mut why = e.to_string();
            super::doc::cut(&mut why, 200);
            format!("not a key profile: {why}")
        })?;
        profile.check()?;
        Ok(profile)
    }

    pub fn to_json(&self) -> Result<String, String> {
        self.check()?;
        serde_json::to_string_pretty(self).map_err(|e| e.to_string())
    }

    pub fn check(&self) -> Result<(), String> {
        if self.format != PROFILE_FORMAT || self.version != PROFILE_VERSION {
            return Err(format!(
                "a key profile says format \"{PROFILE_FORMAT}\", version {PROFILE_VERSION}"
            ));
        }
        if self.name.trim().is_empty() {
            return Err("a key profile has a name".into());
        }
        text_ok(&self.name, "a profile's name", MAX_NAME)?;
        if self.notes.len() > MAX_NOTES {
            return Err(format!("a profile's notes are at most {MAX_NOTES} bytes"));
        }
        if self.keys.len() > MAX_ITEMS || self.recipes.len() > MAX_ITEMS {
            return Err(format!(
                "a profile names at most {MAX_ITEMS} keys and {MAX_ITEMS} recipes"
            ));
        }
        for k in &self.keys {
            text_ok(&k.role, "a key's role", MAX_NAME)?;
            path_ok(&k.path)?;
            if k.role.is_empty() {
                return Err("a key file has a role".into());
            }
        }
        if self
            .keys
            .iter()
            .enumerate()
            .any(|(i, k)| self.keys[..i].iter().any(|o| o.role == k.role))
        {
            return Err("a profile binds each role to one key file".into());
        }
        for r in &self.recipes {
            path_ok(&r.path)?;
        }
        if looks_like_key(&self.name) || looks_like_key(&self.notes) {
            return Err(
                "a key profile names key files by path only: its name or notes read as key bytes"
                    .into(),
            );
        }
        if let Some(fp) = &self.owner_fingerprint {
            fp.check()?;
        }
        Ok(())
    }

    /// A key for each recipe, its roles bound to this profile's key files (paths relative to `base`, the profile
    /// file's folder). Each key file is read through a cap and wiped when dropped.
    pub fn keys(&self, base: &Path) -> Result<Vec<SahKey>, String> {
        self.check()?;
        let mut files = Vec::new();
        for k in &self.keys {
            let bytes = read_capped(&resolve(base, &k.path), MAX_KEY_FILE)?;
            files.push((k.role.clone(), bytes));
        }
        let mut out = Vec::new();
        for r in &self.recipes {
            let path = resolve(base, &r.path);
            let doc = RecipeDoc::from_json(&read_capped(&path, MAX_RECIPE_FILE)?)
                .map_err(|why| format!("{}: {why}", path.display()))?;
            let bound = doc
                .role_names()
                .iter()
                .filter_map(|name| files.iter().find(|(r, _)| r == name))
                .map(|(r, b)| (r.clone(), b.to_vec()))
                .collect();
            out.push(
                SahKey::with_recipe(doc, bound).map_err(|e| format!("{}: {e}", path.display()))?,
            );
        }
        Ok(out)
    }
}

fn path_ok(path: &str) -> Result<(), String> {
    if path.trim().is_empty() {
        return Err("a path is not empty".into());
    }
    text_ok(path, "a path", MAX_PATH)?;
    if looks_like_key(path) {
        return Err("a key profile names key files by path only: a path reads as key bytes".into());
    }
    Ok(())
}

/// The first field anywhere in `v` named as key bytes are.
fn key_field(v: &serde_json::Value) -> Option<String> {
    match v {
        serde_json::Value::Object(o) => o.iter().find_map(|(k, v)| {
            KEY_FIELDS
                .iter()
                .any(|f| f.eq_ignore_ascii_case(k))
                .then(|| k.clone())
                .or_else(|| key_field(v))
        }),
        serde_json::Value::Array(a) => a.iter().find_map(key_field),
        _ => None,
    }
}

fn resolve(base: &Path, path: &str) -> PathBuf {
    let p = Path::new(path);
    if p.is_absolute() {
        p.to_path_buf()
    } else {
        base.join(p)
    }
}

fn read_capped(path: &Path, max: u64) -> Result<Zeroizing<Vec<u8>>, String> {
    let mut out = Zeroizing::new(Vec::new());
    std::fs::File::open(path)
        .and_then(|f| f.take(max + 1).read_to_end(&mut out))
        .map_err(|e| format!("{}: {e}", path.display()))?;
    if out.len() as u64 > max {
        return Err(format!("{}: over {max} bytes", path.display()));
    }
    Ok(out)
}

#[cfg(test)]
#[allow(clippy::unwrap_used)]
mod tests {
    use super::*;

    fn profile() -> KeyProfile {
        let mut p = KeyProfile::new("My server");
        p.keys.push(KeyRef {
            role: "key".into(),
            path: "keys/server.key".into(),
        });
        p.recipes.push(RecipeRef {
            path: "recipe.json".into(),
        });
        p
    }

    #[test]
    fn profiles_round_trip_and_hold_paths_only() {
        let p = profile();
        let text = p.to_json().unwrap();
        assert_eq!(KeyProfile::from_json(text.as_bytes()).unwrap(), p);
        let refused = |json: String| KeyProfile::from_json(json.as_bytes()).unwrap_err();
        // A key field by name, at the top or nested: refused and not quoted.
        let secret = "00112233445566778899aabbccddeeff";
        for field in ["key", "Hex", "secret"] {
            let why = refused(text.replacen(
                "\"name\"",
                &format!("\"{field}\": \"{secret}\", \"name\""),
                1,
            ));
            assert!(
                why.contains("by path only") && !why.contains(secret),
                "{why}"
            );
        }
        let why = refused(text.replace("\"role\": \"key\"", "\"role\": \"key\", \"bytes\": [1,2]"));
        assert!(why.contains("by path only"), "{why}");
        // Key bytes put where a path or the notes go.
        for path in [
            secret,
            "MDAxMTIyMzM0NDU1NjY3Nzg4OTlhYWJiY2NkZGVlZmY=",
            "-----BEGIN PRIVATE KEY-----",
        ] {
            let mut bad = profile();
            bad.keys[0].path = path.into();
            assert!(bad.to_json().is_err(), "{path}");
            let mut bad = profile();
            bad.notes = path.into();
            assert!(bad.to_json().is_err(), "{path}");
        }
        // Other bad profiles.
        assert!(refused(text.replace("sah-key-profile", "x")).contains("format"));
        assert!(refused(text.replace("\"My server\"", "\"\"")).contains("name"));
        assert!(
            refused(text.replace("\"recipes\"", "\"other\": 1, \"recipes\""))
                .contains("unknown field")
        );
        let mut twice = profile();
        twice.keys.push(KeyRef {
            role: "key".into(),
            path: "b.key".into(),
        });
        assert!(twice.to_json().is_err());
    }

    /// `docs/sah-profile.schema.json` is the schema of a key profile (with its owner fingerprint), written from the
    /// types: when it differs it is written again and the test fails once.
    #[test]
    fn the_profile_schema_file_is_current() {
        let schema = schemars::schema_for!(KeyProfile);
        let text = serde_json::to_string_pretty(&schema).unwrap() + "\n";
        let path = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../docs/sah-profile.schema.json");
        let old = std::fs::read_to_string(&path).unwrap_or_default();
        if old != text {
            std::fs::write(&path, &text).unwrap();
            panic!(
                "docs/sah-profile.schema.json was stale and has been written again: run the test again"
            );
        }
    }

    /// A profile's keys open its recipes with the key files it names, read from paths relative to it.
    #[test]
    fn a_profile_binds_its_key_files_to_its_recipes() {
        let dir = tempfile::tempdir().unwrap();
        std::fs::create_dir(dir.path().join("keys")).unwrap();
        std::fs::write(
            dir.path().join("keys").join("server.key"),
            b"a throwaway passphrase",
        )
        .unwrap();
        std::fs::write(
            dir.path().join("recipe.json"),
            r#"{"format":"sah-recipe","version":1,"roles":[{"name":"key"}],"layers":[{"kind":"bytewise","scheme":{"kind":"xor"}}]}"#,
        )
        .unwrap();
        let keys = profile().keys(dir.path()).unwrap();
        assert_eq!(keys.len(), 1);
        let mut missing = profile();
        missing.keys[0].path = "keys/gone.key".into();
        assert!(missing.keys(dir.path()).is_err());
    }
}
