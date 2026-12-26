//! Sound viewer commands. A WAV of a client is shown as the game reads it, with what a browser can play of it; it is replaced
//! in its own form ([`crate::legacy::own_format`]).

use std::path::PathBuf;

use serde::Serialize;
use studio_formats::sound::shape::Shape;
use studio_formats::sound::{self, ImportReport, WaveInfo, wave_to_pcm16_wav};
use tauri::State;
use tauri::ipc::Response;

use crate::error::{CommandError, CommandResult};
use crate::state::{AppState, OpenArchive};

/// What an entry holds, as far as the game's reader goes.
#[derive(Debug, Clone)]
pub enum Loaded {
    Wave {
        bytes: Vec<u8>,
        sound: WaveInfo,
    },
    /// A file the game refuses, and why.
    Refused {
        error: String,
    },
}

/// An open sound and the archive entry it came from.
pub struct SoundDoc {
    pub archive_id: u64,
    pub entry: usize,
    pub title: String,
    pub current: Loaded,
    /// The entry's bytes as stored (or staged).
    pub stored: Vec<u8>,
    pub current_bytes: usize,
    /// The file built, its report and the file it came from: empty for this sound as PCM.
    pub replacement: Option<(Vec<u8>, ImportReport, String)>,
    /// The part kept and the level the replacement was built with, when it was trimmed or levelled.
    pub shape: Option<Shape>,
    pub from_staged: bool,
    pub revision: u64,
    /// `Ok` when the entry is a WAV written back in its own form, else why not.
    pub own_form: Result<(), String>,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct SoundView {
    /// "WAV" or "refused".
    pub container: String,
    pub sound: Option<WaveInfo>,
    pub summary: Option<String>,
    /// The MIME type of `sound_audio`'s bytes, or null when nothing is playable.
    pub playable: Option<String>,
    pub error: Option<String>,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct SoundReplacement {
    pub view: SoundView,
    pub report: ImportReport,
    pub file: String,
    pub size: usize,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct SoundInfo {
    pub sound_id: u64,
    pub archive_id: u64,
    pub entry: usize,
    pub title: String,
    pub current: SoundView,
    pub current_bytes: usize,
    /// It is ADPCM, which [`sound_to_pcm`] turns into PCM.
    pub adpcm: bool,
    pub read_only_reason: Option<String>,
    pub replacement: Option<SoundReplacement>,
    pub from_staged: bool,
    pub revision: u64,
}

fn load(bytes: &[u8]) -> Loaded {
    match sound::read_sound(bytes) {
        Ok(sound) => Loaded::Wave {
            bytes: bytes.to_vec(),
            sound,
        },
        Err(e) => Loaded::Refused {
            error: e.to_string(),
        },
    }
}

fn view(l: &Loaded) -> SoundView {
    match l {
        Loaded::Wave { sound, .. } => SoundView {
            container: "WAV".into(),
            summary: Some(sound.encoding()),
            playable: Some("audio/wav".into()),
            error: None,
            sound: Some(sound.clone()),
        },
        Loaded::Refused { error } => SoundView {
            container: "refused".into(),
            sound: None,
            summary: None,
            playable: None,
            error: Some(error.clone()),
        },
    }
}

fn is_adpcm(doc: &SoundDoc) -> bool {
    sound::legacy_wave::is_adpcm(&doc.stored)
}

fn info(id: u64, doc: &SoundDoc) -> SoundInfo {
    let adpcm = is_adpcm(doc);
    let why_not = doc.own_form.as_ref().err().filter(|_| !adpcm);
    SoundInfo {
        sound_id: id,
        archive_id: doc.archive_id,
        entry: doc.entry,
        title: doc.title.clone(),
        current: view(&doc.current),
        current_bytes: doc.current_bytes,
        adpcm,
        read_only_reason: why_not.map(|why| crate::legacy::own_format::not_written(why)),
        replacement: doc
            .replacement
            .as_ref()
            .map(|(payload, report, file)| SoundReplacement {
                view: SoundView {
                    container: "WAV".into(),
                    summary: Some(report.sound.encoding()),
                    playable: Some("audio/wav".into()),
                    error: None,
                    sound: Some(report.sound.clone()),
                },
                report: report.clone(),
                file: file.clone(),
                size: payload.len(),
            }),
        from_staged: doc.from_staged,
        revision: doc.revision,
    }
}

fn with_doc<T>(
    state: &AppState,
    id: u64,
    f: impl FnOnce(&mut SoundDoc) -> CommandResult<T>,
) -> CommandResult<T> {
    let mut docs = state.sounds();
    let doc = docs
        .get_mut(&id)
        .ok_or_else(|| CommandError::not_found(format!("sound {id} is not open")))?;
    f(doc)
}

fn read_doc(
    archive: &OpenArchive,
    archive_id: u64,
    entry: usize,
    title: String,
    staged: Option<PathBuf>,
) -> CommandResult<SoundDoc> {
    let (bytes, from_staged) = match staged {
        Some(p) => (
            std::fs::read(&p)
                .map_err(|e| CommandError::new("io", format!("{}: {e}", p.display())))?,
            true,
        ),
        None => (archive.pack.read_entry(entry)?, false),
    };
    Ok(SoundDoc {
        archive_id,
        entry,
        title,
        current: load(&bytes),
        current_bytes: bytes.len(),
        replacement: None,
        shape: None,
        from_staged,
        own_form: sound::legacy_wave::writable(&bytes).map_err(|e| e.to_string()),
        stored: bytes,
        revision: 0,
    })
}

/// Opens a sound entry of an open archive (its staged replacement when there is one). An entry already open returns
/// the same document.
#[tauri::command]
pub async fn sound_open(
    state: State<'_, AppState>,
    archive_id: u64,
    entry: usize,
) -> CommandResult<SoundInfo> {
    open_sound(&state, archive_id, entry).await
}

/// [`sound_open`] on the app state.
pub(crate) async fn open_sound(
    state: &AppState,
    archive_id: u64,
    entry: usize,
) -> CommandResult<SoundInfo> {
    for _ in 0..3 {
        if let Some((id, doc)) = state
            .sounds()
            .iter()
            .find(|(_, d)| d.archive_id == archive_id && d.entry == entry)
        {
            return Ok(info(*id, doc));
        }
        let generation = state.change_generation();
        let archive = state.archive(archive_id)?;
        let staged = state.staged_replacement(archive_id, entry);
        let title = archive.pack.display_name(entry);
        let doc = tauri::async_runtime::spawn_blocking(move || {
            read_doc(&archive, archive_id, entry, title, staged)
        })
        .await
        .map_err(|e| CommandError::new("internal", format!("open task failed: {e}")))??;
        let mut docs = state.sounds();
        if let Some((existing, d)) = docs
            .iter()
            .find(|(_, d)| d.archive_id == archive_id && d.entry == entry)
        {
            return Ok(info(*existing, d));
        }
        if state.change_generation() != generation {
            continue;
        }
        state.archive(archive_id)?;
        let id = state.next_id();
        let v = view(&doc.current);
        tracing::info!(
            "sound opened: {} ({}{})",
            doc.title,
            v.container,
            v.summary.map(|s| format!(", {s}")).unwrap_or_default()
        );
        let out = info(id, &doc);
        docs.insert(id, doc);
        return Ok(out);
    }
    Err(CommandError::new(
        "busy",
        "the archive's staged changes kept moving while the sound opened; open it again",
    ))
}

#[tauri::command]
pub fn sound_info(state: State<'_, AppState>, sound_id: u64) -> CommandResult<SoundInfo> {
    with_doc(&state, sound_id, |doc| Ok(info(sound_id, doc)))
}

/// The bytes a browser can play (see `SoundView::playable`): an Ogg Opus payload as it is, or a wave converted to
/// 16-bit PCM (the conversion is for the preview only; the game hands the stored wave to XAudio2).
#[tauri::command]
pub async fn sound_audio(
    state: State<'_, AppState>,
    sound_id: u64,
    replacement: bool,
) -> CommandResult<Response> {
    let payload = with_doc(&state, sound_id, |doc| {
        if replacement {
            let (p, _, _) = doc.replacement.as_ref().ok_or_else(|| {
                CommandError::new("invalid_input", "this sound has no replacement")
            })?;
            return Ok(p.clone());
        }
        match &doc.current {
            Loaded::Wave { bytes, .. } => Ok(bytes.clone()),
            Loaded::Refused { error } => Err(CommandError::new(
                "invalid_data",
                format!("the game refuses this sound: {error}"),
            )),
        }
    })?;
    tauri::async_runtime::spawn_blocking(move || Ok(Response::new(wave_to_pcm16_wav(&payload)?)))
        .await
        .map_err(|e| CommandError::new("internal", format!("convert task failed: {e}")))?
}

/// Keeps the ADPCM sound as 16-bit PCM as its replacement.
#[tauri::command]
pub async fn sound_to_pcm(state: State<'_, AppState>, sound_id: u64) -> CommandResult<SoundInfo> {
    to_pcm(&state, sound_id).await
}

/// [`sound_to_pcm`] on the app state.
pub(crate) async fn to_pcm(state: &AppState, sound_id: u64) -> CommandResult<SoundInfo> {
    if !with_doc(state, sound_id, |doc| Ok(is_adpcm(doc)))? {
        return Err(CommandError::new(
            "invalid_input",
            "this sound is not ADPCM",
        ));
    }
    crate::legacy::own_format::replace_sound(state, sound_id, PathBuf::new()).await?;
    with_doc(state, sound_id, |doc| Ok(info(sound_id, doc)))
}

#[tauri::command]
pub fn sound_clear_replacement(
    state: State<'_, AppState>,
    sound_id: u64,
) -> CommandResult<SoundInfo> {
    with_doc(&state, sound_id, |doc| {
        doc.replacement = None;
        doc.shape = None;
        doc.revision += 1;
        Ok(info(sound_id, doc))
    })
}

fn write_atomic(file: &std::path::Path, bytes: &[u8]) -> CommandResult<()> {
    let mut tmp = file.as_os_str().to_owned();
    tmp.push(".partial");
    let tmp = PathBuf::from(tmp);
    if let Err(e) = std::fs::write(&tmp, bytes) {
        let _ = std::fs::remove_file(&tmp);
        return Err(CommandError::new("io", format!("{}: {e}", tmp.display())));
    }
    if let Err(e) = studio_formats::share::replace(&tmp, file) {
        let _ = std::fs::remove_file(&tmp);
        return Err(CommandError::new("io", format!("{}: {e}", file.display())));
    }
    Ok(())
}

/// Exports the sound: `payload` (the file as stored) or `wav` (converted to 16-bit PCM).
#[tauri::command]
pub async fn sound_export(
    state: State<'_, AppState>,
    sound_id: u64,
    replacement: bool,
    format: String,
    file: PathBuf,
) -> CommandResult<usize> {
    crate::project::refuse_export_into(&state, &file, "The export file")?;
    let payload = with_doc(&state, sound_id, |doc| {
        if replacement {
            return doc
                .replacement
                .as_ref()
                .map(|(p, _, _)| p.clone())
                .ok_or_else(|| {
                    CommandError::new("invalid_input", "this sound has no replacement")
                });
        }
        match &doc.current {
            Loaded::Wave { bytes, .. } => Ok(bytes.clone()),
            Loaded::Refused { .. } => Err(CommandError::new(
                "invalid_data",
                "the game refuses this sound; extract the entry from the archive browser instead",
            )),
        }
    })?;
    let path = file.clone();
    let size = tauri::async_runtime::spawn_blocking(move || -> CommandResult<usize> {
        let bytes = match format.as_str() {
            "payload" => payload,
            "wav" => wave_to_pcm16_wav(&payload)?,
            other => {
                return Err(CommandError::new(
                    "invalid_input",
                    format!("unknown export format {other}"),
                ));
            }
        };
        write_atomic(&path, &bytes)?;
        Ok(bytes.len())
    })
    .await
    .map_err(|e| CommandError::new("internal", format!("export task failed: {e}")))??;
    tracing::info!("sound exported to {} ({size} bytes)", file.display());
    Ok(size)
}

#[tauri::command]
pub fn sound_close(state: State<'_, AppState>, sound_id: u64) -> CommandResult<()> {
    state.sounds().remove(&sound_id);
    Ok(())
}
