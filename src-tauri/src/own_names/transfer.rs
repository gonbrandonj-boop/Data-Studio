//! The own names as one file for another project: written out as they are kept, and taken in after the user saw what that
//! changes ([`super`]).

use super::*;

/// What an import changes: of which type or category, and how.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct ImportChange {
    pub what: String,
    pub how: String,
}

#[derive(Debug, Clone, Serialize)]
pub struct Import {
    pub changes: Vec<ImportChange>,
    /// Of the file and the names here that the changes were made from ([`stamp`]).
    pub stamp: String,
    /// The names after it; none while it was only looked at.
    pub names: Option<OwnNames>,
}

/// `now` with the names of `from` in it: its types' names take the place of those here, and a category (the same one by
/// its id, else by its name) becomes what it is there. What only `now` has stays.
fn merged(mut now: Names, from: &Names) -> CommandResult<Names> {
    for (&of, named) in &from.types {
        let name = Some(named.name.clone());
        let note = Some(named.note.clone());
        apply(&mut now, Change::Type { of, name, note })?;
    }
    for c in &from.categories {
        let find = |same: &dyn Fn(&Category) -> bool| now.categories.iter().position(same);
        let here = find(&|n| n.id == c.id)
            .or_else(|| find(&|n| is_id(&n.id) && same_name(&n.name, &c.name)));
        let Some(here) = here else {
            now.categories.push(c.clone());
            continue;
        };
        let name = category_name(&now, &now.categories[here].id, &c.name)?;
        let was = &mut now.categories[here];
        *was = Category {
            id: was.id.clone(),
            name,
            extra: was.extra.clone(),
            ..c.clone()
        };
    }
    if now.categories.len() > MAX_CATEGORIES {
        return Err(invalid(format!("{MAX_CATEGORIES} categories at most")));
    }
    Ok(now)
}

fn count(n: usize, what: &str) -> String {
    format!("{n} {what}{}", if n == 1 { "" } else { "s" })
}

fn type_changes(was: &TypeName, now: &TypeName) -> Vec<String> {
    let mut how = Vec::new();
    if was.name != now.name {
        how.push(match (was.name.is_empty(), now.name.is_empty()) {
            (true, _) => format!("\"{}\"", now.name),
            (_, true) => format!("the built-in name instead of \"{}\"", was.name),
            _ => format!("\"{}\" instead of \"{}\"", now.name, was.name),
        });
    }
    if was.note != now.note {
        how.push(match now.note.is_empty() {
            true => "no note".into(),
            false => format!("note \"{}\"", now.note),
        });
    }
    how
}

fn category_changes(was: Option<&Category>, now: &Category) -> Vec<String> {
    let Some(was) = was else {
        let (types, items) = (
            count(now.types.len(), "type"),
            count(now.items.len(), "item"),
        );
        return vec![format!("new: {types}, {items}")];
    };
    let mut how = Vec::new();
    if was.name != now.name {
        how.push(format!("named \"{}\"", now.name));
    }
    if was.color != now.color {
        how.push(match now.color.is_empty() {
            true => "no color".into(),
            false => format!("color {}", now.color),
        });
    }
    if was.icon != now.icon {
        how.push(match now.icon {
            Some(_) => "another icon".into(),
            None => "no icon".into(),
        });
    }
    for (what, was, now) in [
        ("type", &was.types, &now.types),
        ("item", &was.items, &now.items),
    ] {
        for (n, way) in [
            (now.difference(was).count(), "in"),
            (was.difference(now).count(), "out"),
        ] {
            if n > 0 {
                how.push(format!("{} {way}", count(n, what)));
            }
        }
    }
    how
}

/// How `now` differs from `was`, in the words the import shows.
fn changes(was: &Names, now: &Names) -> Vec<ImportChange> {
    let none = TypeName::default();
    let types = now.types.iter().map(|(of, t)| {
        let how = type_changes(was.types.get(of).unwrap_or(&none), t);
        (format!("Type {of}"), how)
    });
    let categories = now.categories.iter().map(|c| {
        let old = was.categories.iter().find(|o| o.id == c.id);
        let name = &old.unwrap_or(c).name;
        (format!("Category {name}"), category_changes(old, c))
    });
    types
        .chain(categories)
        .filter(|(_, how)| !how.is_empty())
        .map(|(what, how)| ImportChange {
            what,
            how: how.join(", "),
        })
        .collect()
}

/// The names in the file the user chose to take in.
fn read_import(file: &Path) -> CommandResult<Names> {
    let (Some(dir), Some(name)) = (file.parent(), file.file_name()) else {
        return Err(invalid("That is no file"));
    };
    let name = name.to_string_lossy();
    if !file.is_file() {
        return Err(CommandError::not_found(format!("{name} is not there")));
    }
    let names: Names = versioned_file::load(dir, &name, MAX_FILE)?;
    if names.version > VERSION {
        return Err(CommandError::new(
            "unsupported",
            format!("{name} is from a newer studio: update the studio to take it in"),
        ));
    }
    let names = shown(names);
    if names.types.is_empty() && names.categories.is_empty() {
        return Err(invalid(format!("{name} has no names or categories in it")));
    }
    Ok(names)
}

/// The content of both sides of an import: the list of changes only counts what goes in and out of a category.
fn stamp(now: &Names, from: &Names) -> CommandResult<String> {
    let both = serde_json::to_vec(&(now, from))?;
    let hash = studio_formats::crypto::sha256(&both);
    Ok(hash.iter().map(|b| format!("{b:02x}")).collect())
}

/// What `file` changes, and the [`stamp`] of that. Only looks while `seen` is none; else takes it in, when both sides
/// are still as at the look that gave the stamp `seen`.
pub(super) fn import(
    dir: &Path,
    file: &Path,
    seen: Option<&str>,
) -> CommandResult<(Vec<ImportChange>, String)> {
    let from = read_import(file)?;
    let Some(seen) = seen else {
        let now: Names = versioned_file::load(dir, FILE, MAX_FILE)?;
        return Ok((
            changes(&now, &merged(now.clone(), &from)?),
            stamp(&now, &from)?,
        ));
    };
    let mut done = Vec::new();
    update(dir, |now| {
        if stamp(now, &from)? != seen {
            return Err(CommandError::new(
                "changed",
                "The file or the names here changed after this list was made: look at the file again",
            ));
        }
        let next = merged(now.clone(), &from)?;
        done = changes(now, &next);
        *now = next;
        Ok(())
    })?;
    Ok((done, seen.to_owned()))
}

/// Writes the names into `file`, as they are kept.
pub(super) fn export(dir: &Path, file: &Path) -> CommandResult<()> {
    let names: Names = versioned_file::load(dir, FILE, MAX_FILE)?;
    if names.types.is_empty() && names.categories.is_empty() {
        return Err(invalid("There are no own names or categories to export"));
    }
    let bytes = serde_json::to_vec_pretty(&names)?;
    studio_formats::archive::extract::write_atomically(file, &bytes)?;
    Ok(())
}

/// A `.json` file the user chose, and no key material.
pub(super) fn chosen(file: &Path) -> CommandResult<()> {
    if let Some(why) = crate::guard::key_material(file) {
        return Err(invalid(format!("{} {why}", file.display())));
    }
    let json = file
        .extension()
        .is_some_and(|e| e.eq_ignore_ascii_case("json"));
    if !file.is_absolute() || !json {
        return Err(invalid("Choose a .json file"));
    }
    Ok(())
}

#[tauri::command]
pub fn own_names_export(
    state: tauri::State<'_, AppState>,
    archive_id: Option<u64>,
    file: PathBuf,
) -> CommandResult<()> {
    chosen(&file)?;
    export(&dir_of(&state, archive_id)?, &file)
}

/// `seen`: the stamp of the changes the user saw; none only looks.
#[tauri::command]
pub fn own_names_import(
    state: tauri::State<'_, AppState>,
    archive_id: Option<u64>,
    file: PathBuf,
    seen: Option<String>,
) -> CommandResult<Import> {
    chosen(&file)?;
    let dir = dir_of(&state, archive_id)?;
    let done = seen.is_some();
    let (changes, stamp) = import(&dir, &file, seen.as_deref())?;
    let names = done.then(|| names(Ok(dir)));
    Ok(Import {
        changes,
        stamp,
        names,
    })
}
