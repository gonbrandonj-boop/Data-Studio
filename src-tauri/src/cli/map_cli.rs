//! The way in for a session outside the studio that proposes map changes (the map tab's Proposals panel):
//! `--map-commands` prints the command list, and `--map-read <client> <map>` prints a map's rows and the folder its
//! proposals go in. Both only read, and print JSON on stdout.

use std::io::Read as _;
use std::path::{Path, PathBuf};

use serde_json::{Map, Value, json};
use studio_formats::archive::ClientArchive;
use studio_world::{Half, List};

use crate::commands::world_proposals::FOLDER;

pub const COMMANDS_ARG: &str = "--map-commands";
pub const READ_ARG: &str = "--map-read";
pub const USAGE: &str =
    "data-studio.exe --map-commands | --map-read <data.sah | data.spk | -> <server map .svmap>";

/// The command list: the one the map tab checks proposals against.
const CATALOG: &str = include_str!("../../../src/features/servermap/commands/catalog.json");
/// The largest map file read, either half.
pub(super) const MOST_MAP_BYTES: u64 = 64 * 1024 * 1024;

/// What a start with `args` prints and its exit code; `None` when it is not one of these.
pub fn run(args: &[std::ffi::OsString]) -> Option<Result<String, String>> {
    let first = args.first()?.to_str()?;
    match (first, args.len()) {
        (COMMANDS_ARG, 1) => Some(Ok(CATALOG.to_owned())),
        (READ_ARG, 3) => Some(read(Path::new(&args[1]), Path::new(&args[2]))),
        (COMMANDS_ARG | READ_ARG, _) => Some(Err(format!("usage: {USAGE}"))),
        _ => None,
    }
}

pub(super) fn read_bounded(path: &Path) -> Result<Vec<u8>, String> {
    let file =
        std::fs::File::open(path).map_err(|e| format!("{} cannot be read: {e}", path.display()))?;
    let mut bytes = Vec::new();
    file.take(MOST_MAP_BYTES + 1)
        .read_to_end(&mut bytes)
        .map_err(|e| format!("{} cannot be read: {e}", path.display()))?;
    if bytes.len() as u64 > MOST_MAP_BYTES {
        return Err(format!(
            "{} is larger than {MOST_MAP_BYTES} bytes",
            path.display()
        ));
    }
    Ok(bytes)
}

/// A list as the commands name it: the client's placements are `pl:<n>`, its named boxes `boxes`.
fn layer_of(key: &str) -> String {
    match key.strip_prefix("placements ") {
        Some(n) => format!("pl:{n}"),
        None if key == "namedBoxes" => "boxes".to_owned(),
        None => key.to_owned(),
    }
}

fn lists_json(lists: Vec<List>) -> Value {
    Value::Array(
        lists
            .into_iter()
            .filter(|l| l.key != "ground")
            .map(|l| {
                let rows: Vec<Value> = l
                    .rows
                    .into_iter()
                    .map(|r| {
                        Value::Object(
                            r.into_iter()
                                .map(|(k, v)| (k, Value::String(v)))
                                .collect::<Map<_, _>>(),
                        )
                    })
                    .collect();
                json!({ "list": layer_of(&l.key), "label": l.label, "rows": rows })
            })
            .collect(),
    )
}

/// The client `sah` (a `data.sah` or `data.spk`), opened to read.
pub(super) fn open(sah: &Path) -> Result<ClientArchive, String> {
    let profile = std::env::var_os("LOCALAPPDATA").map(PathBuf::from);
    if crate::legacy::places::is_spk(sah) {
        let sets = crate::commands::prefs::spk_key_sets().map_err(|e| e.message)?;
        let known = profile
            .as_deref()
            .map(crate::commands::legacy_open::known_names)
            .unwrap_or_default();
        ClientArchive::from_spk_first(sah, &sets, &known)
    } else {
        ClientArchive::from_sah_with_keys(
            sah,
            crate::legacy::build_pin::is_at,
            &crate::commands::prefs::sah_keys(),
        )
    }
    .map_err(|e| format!("{} cannot be opened: {e}", sah.display()))
}

/// The client's `world\<number>.wld`, read from its archive.
fn client_world(sah: &Path, number: u32) -> Result<Vec<u8>, String> {
    let pack = open(sah)?;
    let want = format!("world\\{number}.wld");
    let entry = (0..pack.entries().len())
        .find(|&i| {
            pack.display_name(i)
                .replace('/', "\\")
                .eq_ignore_ascii_case(&want)
        })
        .ok_or_else(|| format!("The client has no {want}"))?;
    let bytes = pack
        .read_entry_prefix(entry, MOST_MAP_BYTES as usize + 1)
        .map_err(|e| format!("{want} cannot be read: {e}"))?;
    if bytes.len() as u64 > MOST_MAP_BYTES {
        return Err(format!("{want} is larger than {MOST_MAP_BYTES} bytes"));
    }
    Ok(bytes)
}

/// The map's own folder, as the studio names it (world_store.rs `folder`): by its client, else by its server folder.
fn map_folder(client: Option<&Path>, server: &Path, number: u32) -> Option<PathBuf> {
    let profile = PathBuf::from(std::env::var_os("LOCALAPPDATA")?);
    let key = match client {
        Some(sah) => crate::legacy::places::id_of(&crate::commands::archive::canonical(sah)),
        None => {
            let parent = server
                .parent()
                .map(|p| p.to_string_lossy().to_lowercase())
                .unwrap_or_default();
            format!(
                "server-{}",
                hex::encode(&studio_formats::crypto::sha256(parent.as_bytes())[..8])
            )
        }
    };
    Some(
        profile
            .join(crate::edition::NAME)
            .join("world")
            .join(key)
            .join(format!("map-{number}")),
    )
}

/// The rows of both halves of the map `server` (and of `client`'s `world\<n>.wld` unless it is `-`), as saved.
fn read(client: &Path, server: &Path) -> Result<String, String> {
    let server = std::path::absolute(server)
        .map_err(|e| format!("{} cannot be read: {e}", server.display()))?;
    let number = crate::server_maps::number_of(&server)
        .ok_or("The server map's file name does not start with its number")?;
    let client = (client != Path::new("-"))
        .then(|| crate::legacy::places::sah_of(client).map_err(|e| e.to_string()))
        .transpose()?;
    let server_rows = Half::Server
        .rows(&read_bounded(&server)?)
        .map_err(|e| format!("The server map cannot be read: {e}"))?;
    let client_rows = match &client {
        Some(sah) => Some(
            Half::Client
                .rows(&client_world(sah, number)?)
                .map_err(|e| format!("The client's map cannot be read: {e}"))?,
        ),
        None => None,
    };
    let proposals = map_folder(client.as_deref(), &server, number)
        .map(|f| f.join(FOLDER).to_string_lossy().into_owned());
    let out = json!({
        "map": number,
        "proposals": proposals,
        "note": "Rows as saved, numbered from 0; unsaved edits of an open tab are not in them.",
        "server": lists_json(server_rows),
        "client": client_rows.map(lists_json),
    });
    serde_json::to_string_pretty(&out).map_err(|e| e.to_string())
}

#[cfg(test)]
#[allow(clippy::unwrap_used)]
mod tests {
    use super::*;

    #[test]
    fn the_command_list_is_the_map_tabs_and_is_json() {
        let v: Value = serde_json::from_str(CATALOG).unwrap();
        let names: Vec<&str> = v["commands"]
            .as_array()
            .unwrap()
            .iter()
            .map(|c| c["name"].as_str().unwrap())
            .collect();
        assert!(
            names.contains(&"move") && names.contains(&"note_add"),
            "{names:?}"
        );
        assert_eq!(run(&["--map-commands".into()]).unwrap().unwrap(), CATALOG);
    }

    #[test]
    fn wrong_arguments_are_refused_and_other_starts_pass() {
        assert!(
            run(&["--map-commands".into(), "x".into()])
                .unwrap()
                .is_err()
        );
        assert!(run(&["--map-read".into(), "a".into()]).unwrap().is_err());
        assert!(run(&["file.sah".into()]).is_none());
        let why = run(&["--map-read".into(), "-".into(), "nomap.svmap".into()])
            .unwrap()
            .unwrap_err();
        assert!(why.contains("number"), "{why}");
    }

    #[test]
    fn client_lists_are_named_as_the_commands_name_them() {
        assert_eq!(layer_of("placements 3"), "pl:3");
        assert_eq!(layer_of("namedBoxes"), "boxes");
        assert_eq!(layer_of("npcs"), "npcs");
    }
}
