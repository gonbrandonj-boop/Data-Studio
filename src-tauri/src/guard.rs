//! Key files: a path that names one ([`key_material`]) is never copied into a client, read for a build or passed to
//! another program.
//!
//! It never touches the file system. A relative or drive-relative spelling is made absolute the way Windows opens it
//! ([`std::path::absolute`], `GetFullPathNameW`, which only reads the process's current directories), and every
//! segment is read as Windows reads it (stream suffixes and trailing dots and spaces dropped). Device and NT namespace
//! prefixes (`\\?\`, `\\.\`, `\??\`, `GLOBALROOT\??\`, `Global\`) are read through. Short names (`SIGNIN~1`), links and
//! device paths (`\\?\GLOBALROOT\Device\…`) are not resolved: that would mean opening the path or asking the system.

use std::path::{Path, PathBuf};

/// What a refusal says of a key file.
pub(crate) const KEY_FILE: &str = "names a key file (.key, .p8 or .dpapi)";

const KEY_EXTENSIONS: [&str; 3] = [".key", ".p8", ".dpapi"];

/// Why `path` is key material, or `None` ([`refused_argument`]). Read from the name alone, never by opening it.
pub(crate) fn key_material(path: &Path) -> Option<&'static str> {
    refused_argument(&path.to_string_lossy())
}

/// Makes a path absolute as Windows would open it; `None` when it cannot.
type Absolute<'a> = &'a dyn Fn(&Path) -> Option<PathBuf>;

/// Why `text` (a process argument, or a path) is refused, or `None`. It is refused when, in its normal spelling
/// ([`normalize`], made absolute against the process's current directories), or in that of any drive spelling (`X:\…`)
/// inside it ([`refused_against`]), its file name ([`Path::file_name`]) ends in `.key`, `.p8` or `.dpapi`, or the whole
/// text does ([`KEY_FILE`]).
pub(crate) fn refused_argument(text: &str) -> Option<&'static str> {
    refused_against(text, &|path| std::path::absolute(path).ok())
}

/// The spelling the guard matches `text` in ([`normalize`]: lower case, `\`, absolute, stream suffixes and trailing
/// dots dropped, `.` and `..` resolved), made absolute against `cwd` when given (as [`refused_argument_in`]), else
/// against the process's current directories. The process runner compares folders in it, so a path is the same
/// however it is spelled.
pub(crate) fn normal_spelling(text: &str, cwd: Option<&Path>) -> String {
    match cwd {
        Some(cwd) => normalize(text, &|path| std::path::absolute(cwd.join(path)).ok()),
        None => normalize(text, &|path| std::path::absolute(path).ok()),
    }
}

/// [`refused_argument`] with `absolute` standing for [`std::path::absolute`] (tests give it a current directory of
/// their own, so nothing global changes). The text is read whole, then from each drive spelling (`X:\`) inside its
/// [`clean`]ed form: a prefix [`clean`] does not know, an option's joined value (`--keys=D:\…`) or a list still names
/// the drive path it holds.
fn refused_against(text: &str, absolute: Absolute<'_>) -> Option<&'static str> {
    let cleaned = clean(text);
    let bytes = cleaned.as_bytes();
    // Every start is an ASCII letter, so a char boundary.
    let tails = (1..bytes.len().saturating_sub(2))
        .filter(|&i| {
            bytes[i].is_ascii_alphabetic() && bytes[i + 1] == b':' && bytes[i + 2] == b'\\'
        })
        .map(|i| &cleaned[i..]);
    std::iter::once(text)
        .chain(tails)
        .find_map(|spelling| refused_spelling(spelling, absolute))
}

/// [`refused_against`] for one spelling.
fn refused_spelling(text: &str, absolute: Absolute<'_>) -> Option<&'static str> {
    let normal = normalize(text, absolute);
    let name = Path::new(&normal)
        .file_name()
        .map(|name| name.to_string_lossy().into_owned())
        .unwrap_or_default();
    let whole = clean(text).to_lowercase();
    let whole = whole.trim().trim_end_matches(['.', ' ']);
    if is_key_name(&name) || is_key_name(whole) {
        return Some(KEY_FILE);
    }
    None
}

fn is_key_name(name: &str) -> bool {
    KEY_EXTENSIONS.iter().any(|ext| name.ends_with(ext))
}

/// The prefixes that open the DOS device namespace (`\??`): the verbatim and device prefixes, and the NT spelling Win32
/// passes through as it is. Only these: a leading `\GLOBAL??\` or `\DosDevices\` is root-relative in Win32.
const DEVICE_PREFIXES: [&str; 3] = [r"\\?\", r"\\.\", r"\??\"];
/// Inside the namespace, the names that lead back into it from `GLOBALROOT\` (the object root): `\??`, `\GLOBAL??` and
/// the `\DosDevices` link.
const NAMESPACE_DIRS: [&str; 3] = [r"??\", r"global??\", r"dosdevices\"];

/// `text` without the leading `prefix` (ASCII case ignored).
fn strip_ci<'a>(text: &'a str, prefix: &str) -> Option<&'a str> {
    text.get(..prefix.len())
        .filter(|start| start.eq_ignore_ascii_case(prefix))
        .map(|_| &text[prefix.len()..])
}

/// Quotes stripped, `/` read as `\`, and a leading device prefix ([`DEVICE_PREFIXES`]) read through, so the path is one
/// [`std::path::absolute`] normalizes. After the prefix, every `GLOBALROOT\` followed by one of [`NAMESPACE_DIRS`]
/// and every `Global\` (the link to `\GLOBAL??`) is dropped, in any order and number; then `UNC\` reads as `\\`. The
/// whole is repeated until nothing changes: `\\?\GLOBALROOT\??\GLOBALROOT\??\D:\x` and `\??\Global\D:\x` read `D:\x`.
/// A device path (`\\?\GLOBALROOT\Device\…`) is left rooted (`\Device\…`): naming its drive would mean asking the
/// system.
fn clean(text: &str) -> String {
    let mut text = text.replace(['"', '\''], "").replace('/', "\\");
    // Each pass that changes the text makes it shorter, so this ends.
    while let Some(rest) = DEVICE_PREFIXES
        .iter()
        .find_map(|prefix| strip_ci(&text, prefix))
    {
        let mut rest = rest;
        loop {
            if let Some(after) = strip_ci(rest, r"globalroot\") {
                match NAMESPACE_DIRS.iter().find_map(|dir| strip_ci(after, dir)) {
                    Some(inside) => rest = inside,
                    None => {
                        rest = &rest[r"globalroot".len()..];
                        break;
                    }
                }
            } else if let Some(inside) = strip_ci(rest, r"global\") {
                rest = inside;
            } else {
                break;
            }
        }
        text = match strip_ci(rest, r"unc\") {
            Some(share) => format!(r"\\{share}"),
            None => rest.to_owned(),
        };
    }
    text
}

/// One spelling of `text` for matching, as Windows opens it: [`clean`]ed; made absolute (a relative or drive-relative
/// path joins the current directory, or the drive's); lower case; each segment cut at its first `:` (an NTFS stream,
/// `Keys::$INDEX_ALLOCATION` opens `Keys`) and stripped of trailing dots and spaces (`Keys.` opens `Keys`); runs of
/// `\` collapsed; `.` and `..` resolved. When it cannot be made absolute, a drive-relative `D:x` reads as `D:\x`.
fn normalize(text: &str, absolute: Absolute<'_>) -> String {
    let cleaned = clean(text);
    let full = if cleaned.is_empty() {
        cleaned
    } else {
        absolute(Path::new(&cleaned))
            .map(|path| clean(&path.to_string_lossy()))
            .unwrap_or(cleaned)
    };
    let full = full.to_lowercase();
    let bytes = full.as_bytes();
    let (drive, rest) = if bytes.len() >= 2 && bytes[0].is_ascii_alphabetic() && bytes[1] == b':' {
        full.split_at(2)
    } else {
        ("", full.as_str())
    };
    let rooted = !drive.is_empty() || rest.starts_with('\\');
    let mut parts: Vec<&str> = Vec::new();
    for part in rest.split('\\') {
        let part = part.split(':').next().unwrap_or_default();
        let part = match part {
            "." | ".." => part,
            _ => part.trim_end_matches(['.', ' ']),
        };
        match part {
            "" | "." => {}
            ".." => match parts.last() {
                Some(&last) if last != ".." => {
                    parts.pop();
                }
                // `..` above the root stays at the root; above a relative start it is kept.
                _ if rooted => {}
                _ => parts.push(".."),
            },
            part => parts.push(part),
        }
    }
    let mut out = String::from(drive);
    if rooted {
        out.push('\\');
    }
    out.push_str(&parts.join("\\"));
    out
}

#[cfg(test)]
#[allow(clippy::unwrap_used, clippy::expect_used)]
mod tests {
    use super::*;

    #[test]
    fn other_arguments_pass() {
        for text in [
            "--self-check",
            "--pack-key",
            r"C:\keys\x.p8x",
            r"C:\keys\x.p8.bak",
            r"C:\keys\notes.p8.txt",
            // Windows resolves `..` lexically: the `.p8` folder is never opened.
            r"C:\keys\x.p8\..\y.txt",
            // UNC paths and URLs are not refused as such (A4 passes `--live https://…`).
            r"\\server\share\x",
            r"\??\UNC\server\share\x",
            "https://cdn.example.net/live",
            "",
        ] {
            assert_eq!(refused_argument(text), None, "{text}");
        }
    }

    /// [`std::path::absolute`] as Windows runs it with the current directory `cwd` and no other drive's current
    /// directory set (another drive's relative path starts at its root). No process state is read or changed.
    fn absolute_in(cwd: &'static str) -> impl Fn(&Path) -> Option<PathBuf> {
        move |path| {
            let text = path.to_string_lossy();
            let b = text.as_bytes();
            let drive = b.len() >= 2 && b[0].is_ascii_alphabetic() && b[1] == b':';
            Some(PathBuf::from(
                if text.starts_with(r"\\") || (drive && text[2..].starts_with('\\')) {
                    text.into_owned()
                } else if text.starts_with('\\') {
                    format!("{}{text}", &cwd[..2])
                } else if drive && text[..1].eq_ignore_ascii_case(&cwd[..1]) {
                    format!(r"{cwd}\{}", &text[2..])
                } else if drive {
                    format!(r"{}\{}", &text[..2], &text[2..])
                } else {
                    format!(r"{cwd}\{text}")
                },
            ))
        }
    }

    #[test]
    fn normal_spelling() {
        let work = absolute_in(r"C:\work\in");
        assert_eq!(
            normalize(r"D:/Keys//.\a\..\Signing\", &work),
            r"d:\keys\signing"
        );
        assert_eq!(normalize("C:x.p8", &work), r"c:\work\in\x.p8");
        assert_eq!(normalize(r"\\?\C:\a\..\..\b", &work), r"c:\b");
        assert_eq!(normalize(r"..\a\.\b", &work), r"c:\work\a\b");
        assert_eq!(normalize(r"\\server\share\x", &work), r"\server\share\x");
        assert_eq!(
            normalize(r"\\?\UNC\server\share\x", &work),
            r"\server\share\x"
        );
        assert_eq!(normalize(r"\??\C:\a\b", &work), r"c:\a\b");
        assert_eq!(normalize(r"\\?\Global\C:\a", &work), r"c:\a");
        assert_eq!(
            normalize(r"\??\GLOBALROOT\??\GLOBALROOT\DosDevices\C:\a", &work),
            r"c:\a"
        );
        // Root-relative, not a namespace: on the current drive.
        assert_eq!(normalize(r"\GLOBAL??\x", &work), r"c:\global??\x");
        assert_eq!(normalize(r"\DosDevices\..\x", &work), r"c:\x");
        // A device path stays one (its drive is unknown without asking the system).
        assert_eq!(
            normalize(r"\\?\GLOBALROOT\Device\HarddiskVolume3\x", &work),
            r"c:\device\harddiskvolume3\x"
        );
        assert_eq!(normalize(r"\\?\GLOBALROOT\??\C:\a", &work), r"c:\a");
        assert_eq!(normalize(r"\\?\globalroot\Global??\C:\a", &work), r"c:\a");
        assert_eq!(
            normalize(r"\??\UNC\server\share\x", &work),
            r"\server\share\x"
        );
        assert_eq!(
            normalize(r"D:\Keys.\signing::$INDEX_ALLOCATION\x . ", &work),
            r"d:\keys\signing\x"
        );
        // Without an absolute path: a drive-relative path reads from the drive's root, `..` stays at the start.
        let none = |_: &Path| -> Option<PathBuf> { None };
        assert_eq!(normalize(r"D:Keys\x", &none), r"d:\keys\x");
        assert_eq!(normalize(r"..\a", &none), r"..\a");
    }
}
