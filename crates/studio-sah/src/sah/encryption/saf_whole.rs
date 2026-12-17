//! A layer run over all of a whole data.saf's bytes at once (a script; its length may change): its plain bytes are
//! made by one pass when data.saf opens, kept in a [`Spill`] (a temporary file, encrypted under a key made for it
//! alone, so no plain byte reaches the disk), and read from there; a save writes data.saf anew, its new plain bytes
//! spilled the same way, and at the save's end the layer runs once over all of them ([`super::Levels::seal_flush`]).
//!
//! A script streams through its pass. Any other layer that does not run from any byte (a frame, layers by size, a
//! codec, text armor, a shuffle, a reversal, a cipher with a kept short last block, ...) runs as it does over a
//! data.sah, in memory: its stored bytes are at most [`MAX_ENTRY_STORED`] and its plain bytes at most [`MAX_OUTPUT`].

use std::fs::File;
use std::io::Write;
use std::sync::{Arc, Mutex};

/// Writes bytes at a plain offset of the stored file.
type WriteAt<'a> = dyn FnMut(u64, &[u8]) -> Result<(), String> + 'a;
/// Reads bytes at an offset of the stored file.
type ReadAt<'a> = dyn Fn(u64, &mut [u8]) -> Result<(), String> + 'a;

use studio_crypt::stream::{self, Rounds, StreamCipher};
use zeroize::Zeroizing;

use super::super::doc::{Kept, MAX_OUTPUT, ScriptLang};
use super::super::layers::{self, Layer};
use super::super::steps::Run;
use super::{Bound, MAX_ENTRY_STORED, PIECE};

const CHACHA: StreamCipher = StreamCipher::ChaCha {
    rounds: Rounds::R20,
    counter: 0,
};

fn io(e: std::io::Error) -> String {
    format!("a temporary file for data.saf could not be read or written ({e})")
}

/// Bytes kept in a temporary file (deleted when closed), encrypted under a key that lives only in memory.
pub(super) struct Spill {
    file: File,
    key: Zeroizing<[u8; 32]>,
    len: u64,
}

impl Spill {
    pub(super) fn new() -> Result<Self, String> {
        let mut key = Zeroizing::new([0u8; 32]);
        super::super::cipher::fill_random(key.as_mut_slice()).map_err(|e| e.to_string())?;
        Ok(Self {
            file: tempfile::tempfile().map_err(io)?,
            key,
            len: 0,
        })
    }

    fn crypt(&self, pos: u64, data: &mut [u8]) -> Result<(), String> {
        stream::apply(self.key.as_slice(), &[0u8; 12], &CHACHA, pos, data)
            .map_err(|e| e.to_string())
    }

    pub(super) fn len(&self) -> u64 {
        self.len
    }

    /// `data` after its bytes.
    pub(super) fn append(&mut self, data: &[u8]) -> Result<(), String> {
        let mut piece = Zeroizing::new(data.to_vec());
        self.crypt(self.len, &mut piece)?;
        crate::sah::saf_store::write_all_at(&self.file, self.len, &piece).map_err(io)?;
        self.len += data.len() as u64;
        Ok(())
    }

    /// `buf` filled from `pos`; refused past its end.
    pub(super) fn read_at(&self, pos: u64, buf: &mut [u8]) -> Result<(), String> {
        if pos
            .checked_add(buf.len() as u64)
            .is_none_or(|e| e > self.len)
        {
            return Err("a read past the end of data.saf's bytes".into());
        }
        crate::fileio::read_exact_at(&self.file, pos, buf).map_err(io)?;
        self.crypt(pos, buf)
    }
}

/// A spill written through `Write` (a script's streamed output).
struct Appender<'a>(&'a mut Spill);

impl Write for Appender<'_> {
    fn write(&mut self, buf: &[u8]) -> std::io::Result<usize> {
        super::super::budget::not_cancelled().map_err(std::io::Error::other)?;
        self.0.append(buf).map_err(std::io::Error::other)?;
        Ok(buf.len())
    }

    fn flush(&mut self) -> std::io::Result<()> {
        Ok(())
    }
}

/// A script's streamed output given on in order, from 0.
struct Forward<'a> {
    pos: u64,
    write: &'a mut WriteAt<'a>,
}

impl Write for Forward<'_> {
    fn write(&mut self, buf: &[u8]) -> std::io::Result<usize> {
        (self.write)(self.pos, buf).map_err(std::io::Error::other)?;
        self.pos += buf.len() as u64;
        Ok(buf.len())
    }

    fn flush(&mut self) -> std::io::Result<()> {
        Ok(())
    }
}

/// A script's input read from any byte through `read` (its length `len`).
struct Reader<'a> {
    len: u64,
    read: &'a ReadAt<'a>,
}

impl studio_script::ReadAt for Reader<'_> {
    fn len(&self) -> u64 {
        self.len
    }

    fn read_at(&self, offset: u64, buf: &mut [u8]) -> std::io::Result<usize> {
        let n = self.len.saturating_sub(offset).min(buf.len() as u64) as usize;
        (self.read)(offset, &mut buf[..n]).map_err(std::io::Error::other)?;
        Ok(n)
    }
}

/// The script layer of a whole data.saf's recipe: its source, language and the roles it takes.
pub(super) struct Script<'a> {
    pub(super) source: &'a str,
    pub(super) lang: ScriptLang,
    pub(super) roles: &'a [String],
}

/// What runs over all of a whole data.saf's bytes at once.
pub(super) enum Pass<'a> {
    Script(Script<'a>),
    /// Any other layer, in memory; `why` it does not run from any byte.
    Layer {
        layer: &'a Layer,
        why: String,
    },
}

/// [`Pass`], kept while data.saf is open.
enum Over {
    Script {
        source: String,
        lang: ScriptLang,
        roles: Vec<String>,
    },
    /// What reading kept (a cipher's header and trailer, a shuffle's table), written back by a save.
    Layer {
        layer: Box<Layer>,
        kept: Kept,
        why: String,
    },
}

/// Why a layer run in memory is not run over `n` bytes.
fn too_many(why: &str, n: u64, most: u64) -> String {
    format!(
        "{why}; over a whole data.saf it runs over all its bytes at once, in memory, at most {} MiB, not {n} bytes",
        most >> 20
    )
}

/// All `len` bytes read through `read`, at most `most` of them.
fn read_all(
    len: u64,
    most: u64,
    why: &str,
    read: &ReadAt<'_>,
) -> Result<Zeroizing<Vec<u8>>, String> {
    if len > most {
        return Err(too_many(why, len, most));
    }
    let mut data = Zeroizing::new(super::zeros(len)?);
    for (i, piece) in data.chunks_mut(PIECE).enumerate() {
        super::super::budget::not_cancelled()?;
        read((i * PIECE) as u64, piece)?;
    }
    Ok(data)
}

/// The layer over a whole data.saf that runs over all its bytes at once.
pub(super) struct WholePass {
    bound: Arc<Bound>,
    over: Over,
    /// Its plain bytes, made when data.saf opened.
    plain: Spill,
    /// A save's new plain bytes, written in order from the start.
    new: Mutex<Option<Spill>>,
}

impl WholePass {
    /// `pass` of `bound`'s recipe, its plain bytes made from `len` stored bytes read through `read` (none for a
    /// new data.saf).
    pub(super) fn open(
        bound: &Arc<Bound>,
        pass: Pass<'_>,
        len: u64,
        read: &ReadAt<'_>,
    ) -> Result<Self, String> {
        let mut plain = Spill::new()?;
        let ctx = super::saf_context(bound);
        let run = Run::new(&ctx, &bound.doc.params).naming(bound.doc.role_names());
        let over = match pass {
            Pass::Script(script) => {
                if len > 0 {
                    let input = Reader { len, read };
                    super::super::script_layer::run_whole(
                        script.source,
                        script.lang,
                        script.roles,
                        &input,
                        true,
                        &run,
                        &mut Appender(&mut plain),
                    )?;
                }
                Over::Script {
                    source: script.source.to_string(),
                    lang: script.lang,
                    roles: script.roles.to_vec(),
                }
            }
            Pass::Layer { layer, why } => {
                let kept = match len {
                    // A new (or empty) data.saf: nothing stored, nothing plain; a save makes its header anew.
                    0 => layers::fresh(layer),
                    _ => {
                        let data = read_all(len, MAX_ENTRY_STORED, &why, read)?;
                        let (out, kept) =
                            layers::open(std::slice::from_ref(layer), data, &run, "")?;
                        for piece in out.chunks(PIECE) {
                            plain.append(piece)?;
                        }
                        kept.into_iter()
                            .next()
                            .unwrap_or_else(|| layers::fresh(layer))
                    }
                };
                Over::Layer {
                    layer: Box::new(layer.clone()),
                    kept,
                    why,
                }
            }
        };
        Ok(Self {
            bound: bound.clone(),
            over,
            plain,
            new: Mutex::new(None),
        })
    }

    /// Why a save through it cannot keep what it read: a layer that read it so (a codec stream cut short, say).
    pub(super) fn read_only_reason(&self) -> Option<String> {
        match &self.over {
            Over::Layer { kept, .. } => Kept::read_only_reason(std::slice::from_ref(kept)),
            Over::Script { .. } => None,
        }
    }

    pub(super) fn len(&self) -> u64 {
        self.plain.len()
    }

    pub(super) fn read(&self, pos: u64, buf: &mut [u8]) -> Result<(), String> {
        self.plain.read_at(pos, buf)
    }

    /// In a new data.saf: `data` at `pos`, after the bytes written so far.
    pub(super) fn append(&self, pos: u64, data: &[u8]) -> Result<(), String> {
        let mut new = self.new.lock().map_err(|_| "its held bytes were lost")?;
        if new.is_none() {
            *new = Some(Spill::new()?);
        }
        let spill = new.as_mut().ok_or("its held bytes were lost")?;
        if pos != spill.len() {
            return Err("a new data.saf is written in order, from its start".into());
        }
        spill.append(data)
    }

    /// The new plain bytes run through the layer, its stored bytes given to `write` in order from 0, as the script
    /// writes them.
    pub(super) fn seal(&self, write: &mut WriteAt<'_>) -> Result<(), String> {
        let new = self.new.lock().map_err(|_| "its held bytes were lost")?;
        let Some(spill) = new.as_ref() else {
            return Ok(());
        };
        let read = |pos: u64, buf: &mut [u8]| spill.read_at(pos, buf);
        let input = Reader {
            len: spill.len(),
            read: &read,
        };
        let ctx = super::saf_context(&self.bound);
        let run = Run::new(&ctx, &self.bound.doc.params).naming(self.bound.doc.role_names());
        match &self.over {
            Over::Script {
                source,
                lang,
                roles,
            } => {
                super::super::script_layer::run_whole(
                    source,
                    *lang,
                    roles,
                    &input,
                    false,
                    &run,
                    &mut Forward { pos: 0, write },
                )?;
            }
            Over::Layer { layer, kept, why } => {
                let plain = read_all(spill.len(), MAX_OUTPUT as u64, why, &read)?;
                let run = run.sealing();
                let out = layers::seal(
                    std::slice::from_ref(&**layer),
                    plain,
                    &run,
                    std::slice::from_ref(kept),
                    "",
                )?;
                // Its key written into the data, as a data.sah's save refuses it ([`super::super::leak`]).
                if run.taint.is_published() && !self.bound.key_writes {
                    return Err(super::super::doc::KEY_WRITES.into());
                }
                if let Some(why) = run.taint.refusal(&out, !self.bound.key_writes) {
                    return Err(why);
                }
                for (i, piece) in out.chunks(PIECE).enumerate() {
                    super::super::budget::not_cancelled()?;
                    write((i * PIECE) as u64, piece)?;
                }
            }
        }
        Ok(())
    }
}
