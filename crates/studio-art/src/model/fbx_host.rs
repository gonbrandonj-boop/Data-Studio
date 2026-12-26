//! An `.fbx` read outside the studio's own process: [`to_glb`] starts the program's own exe with [`HOST_ARG`] as a
//! child in a Job Object and an AppContainer with no capabilities (`studio-jail`), gives it the file over a pipe and
//! takes back the `.glb` [`super::fbx::to_glb`] makes of it there. ufbx is C code reading a stranger's file: in the
//! child a fault in it ends the child, with no network, no file of the user's and no other process in its reach.
//!
//! The child opens nothing. A picture the `.fbx` names beside itself is asked of the parent by its file name
//! ([`READ`]), and the parent answers through the same `open` an in-process read is given, which reads only beside
//! the model. What comes back is a `.glb` and the notes: the `.glb` is then read by the studio's own reader with the
//! client's limits, as before, so nothing is believed because the child said so.
//!
//! The wire is length-prefixed frames over the child's stdin and stdout, a tag byte first. Every length is checked
//! against its tag's cap before anything is allocated. One child reads one file.

use std::io::{self, ErrorKind, Read, Write};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::{self, RecvTimeoutError};
use std::time::Duration;

use studio_jail::{Exit, profile};

use super::fbx::{
    self, FromFbx, MAX_FBX_BYTES, MAX_SCENE_BYTES, MAX_SIDE_FILE_BYTES, MAX_WORKING_BYTES,
};
use super::obj::Open;
use crate::error::{FormatError, Result};

/// The argument that starts an exe as the `.fbx` reader ([`host_main`]).
pub const HOST_ARG: &str = "--fbx-host";
/// The reader's own AppContainer profile. No other jailed child of the program runs in it: processes of one profile
/// can reach each other, and the script host is handed things a stranger's model file must never be near.
pub const PROFILE: &str = "DataStudio.FbxReader";

const MAGIC: &[u8; 4] = b"DFH\x01";
/// The wire's version: a studio and a child of different builds refuse each other.
const VERSION: u32 = 1;

// Child to parent.
const HELLO: u8 = 1;
const READ: u8 = 2;
const DONE: u8 = 3;
const FAIL: u8 = 4;
// Parent to child.
const FILE: u8 = 10;
const DATA: u8 = 11;
const NONE: u8 = 12;

/// [`NONE`]'s first byte: the file is not there, or it could not be read.
const NOT_FOUND: u8 = 1;
const UNREADABLE: u8 = 2;

/// The longest file name the child may ask for, in bytes.
const MAX_NAME: usize = 1024;
/// The longest message passed either way, in bytes.
const MAX_MESSAGE: usize = 1024;
/// The most pictures one `.fbx` may ask for.
const MAX_READS: usize = 4096;
/// The most notes taken back, and the longest of them in bytes.
const MAX_NOTES: usize = 512;
const MAX_NOTE: usize = 4096;
/// The largest `.glb` taken back: what ufbx's scene may take, and the pictures beside it once more.
pub const MAX_GLB_BYTES: usize = MAX_SCENE_BYTES + 512 * 1024 * 1024;
/// All the pictures of one `.fbx` together, as bytes read for the child: no more than the `.glb` could hold.
const MAX_READ_BYTES: u64 = MAX_GLB_BYTES as u64;
/// What a frame's memory starts at; it grows only as the bytes arrive, never on the length the other side names.
const FRAME_FIRST: usize = 64 * 1024;
/// The pictures the reader may be given, by the ending of their file names (`fbx.rs` reads these four kinds).
const PICTURE_ENDINGS: [&str; 5] = ["png", "jpg", "jpeg", "bmp", "tga"];
/// Names Windows keeps for devices, whatever ending follows them.
const DEVICE_NAMES: [&str; 6] = ["con", "prn", "aux", "nul", "conin$", "conout$"];
const NOT_A_PICTURE: &str =
    "its name is not that of a picture beside the model (.png, .jpg, .jpeg, .bmp, .tga)";

/// The child's committed memory: what ufbx may hold ([`MAX_WORKING_BYTES`], [`MAX_SCENE_BYTES`]), the file twice (its
/// frame and ufbx's copy), the `.glb` it packs and sends, and room for the program itself.
pub const HOST_MEMORY: usize = MAX_WORKING_BYTES
    + MAX_SCENE_BYTES
    + 2 * MAX_FBX_BYTES as usize
    + 2 * MAX_GLB_BYTES
    + 64 * 1024 * 1024;
/// How long one file may take, the parent's reads of its pictures included.
pub const DEADLINE: Duration = Duration::from_secs(300);
/// How long a child that broke off has to finish dying before it is ended.
const EXIT_GRACE: Duration = Duration::from_secs(2);
/// How often a read or write still pending after the child was ended is cancelled.
const CANCEL_EVERY: Duration = Duration::from_millis(200);

const MEMORY: &str = "FBX model: reading it took more memory than the reader is allowed";
const STOPPED: &str = "FBX model: the reader stopped unexpectedly; nothing was taken from the file";

/// How the reader child is started.
#[derive(Debug, Clone)]
pub struct FbxHost {
    /// The exe started with [`HOST_ARG`]: the running program's own, which calls [`host_main`] for it.
    pub exe: PathBuf,
    /// The AppContainer profile the child runs in ([`PROFILE`]). It has no capability and owns no file.
    pub profile: String,
    /// The largest `.glb` taken back, in bytes: the caller's own limit when that is smaller than [`MAX_GLB_BYTES`].
    pub most: usize,
    /// The job's memory cap, instead of [`HOST_MEMORY`] (tests).
    pub memory: Option<usize>,
    /// The wall-clock deadline, instead of [`DEADLINE`] (tests).
    pub deadline: Option<Duration>,
}

impl FbxHost {
    pub fn new(exe: impl Into<PathBuf>, profile: impl Into<String>) -> Self {
        FbxHost {
            exe: exe.into(),
            profile: profile.into(),
            most: MAX_GLB_BYTES,
            memory: None,
            deadline: None,
        }
    }
}

fn bad(what: &str) -> io::Error {
    io::Error::new(
        ErrorKind::InvalidData,
        format!("FBX reader protocol: {what}"),
    )
}

/// Writes one frame: its length, its tag, its parts.
fn write_frame(w: &mut impl Write, tag: u8, parts: &[&[u8]]) -> io::Result<()> {
    let len = 1 + parts.iter().map(|p| p.len()).sum::<usize>();
    let len = u32::try_from(len).map_err(|_| bad("a frame is too long to send"))?;
    w.write_all(&len.to_le_bytes())?;
    w.write_all(&[tag])?;
    for part in parts {
        w.write_all(part)?;
    }
    w.flush()
}

/// Reads one frame, its tag apart from what it carries. The tag is read first and the length checked against
/// `cap_of(tag)` (`None`: a tag not expected here) before the rest is allocated.
fn read_frame(
    r: &mut impl Read,
    cap_of: impl Fn(u8) -> Option<usize>,
) -> io::Result<(u8, Vec<u8>)> {
    let mut head = [0u8; 5];
    r.read_exact(&mut head)?;
    let len = u32::from_le_bytes([head[0], head[1], head[2], head[3]]) as usize;
    let tag = head[4];
    let Some(cap) = cap_of(tag) else {
        return Err(bad("an unexpected frame"));
    };
    if len == 0 || len - 1 > cap {
        return Err(bad("a frame's length is out of bounds"));
    }
    // The length is the other side's word: memory is taken as the bytes arrive, and a frame that ends early is one.
    let want = len - 1;
    let mut body = Vec::new();
    body.try_reserve_exact(want.min(FRAME_FIRST))
        .map_err(|_| bad("no memory for a frame"))?;
    r.by_ref().take(want as u64).read_to_end(&mut body)?;
    if body.len() != want {
        return Err(ErrorKind::UnexpectedEof.into());
    }
    Ok((tag, body))
}

/// At most `most` bytes of `text`, cut at a character.
fn cut(text: &str, most: usize) -> &str {
    let mut end = text.len().min(most);
    while !text.is_char_boundary(end) {
        end -= 1;
    }
    &text[..end]
}

fn text(bytes: &[u8]) -> io::Result<&str> {
    std::str::from_utf8(bytes).map_err(|_| bad("text that is not UTF-8"))
}

/// What the child said in the end: the `.glb`, or why the file gave none.
type Said = std::result::Result<FromFbx, String>;

/// [`DONE`]'s body: a count of notes, each with its length, then the `.glb`.
fn done(mut body: Vec<u8>, most: usize) -> io::Result<FromFbx> {
    let short = || bad("an answer that ends early");
    let u32_at = |at: usize| -> io::Result<usize> {
        let four = body.get(at..at + 4).ok_or_else(short)?;
        Ok(u32::from_le_bytes([four[0], four[1], four[2], four[3]]) as usize)
    };
    let count = u32_at(0)?;
    if count > MAX_NOTES {
        return Err(bad("more notes than a file gives"));
    }
    let mut at = 4;
    let mut notes = Vec::with_capacity(count);
    for _ in 0..count {
        let len = u32_at(at)?;
        if len > MAX_NOTE {
            return Err(bad("a note longer than a file gives"));
        }
        let note = body.get(at + 4..at + 4 + len).ok_or_else(short)?;
        notes.push(plain(text(note)?));
        at += 4 + len;
    }
    let glb = body.split_off(at);
    if glb.len() > most {
        return Err(bad("a model larger than is taken back"));
    }
    Ok(FromFbx { glb, notes })
}

/// Text the child wrote, as it may be shown: a control character, or one that turns the direction of the line, is a
/// space. The child's words are a stranger's once the file broke it.
fn plain(text: &str) -> String {
    let turns = |c: char| matches!(c, '\u{200e}' | '\u{200f}' | '\u{202a}'..='\u{202e}' | '\u{2066}'..='\u{2069}');
    text.chars()
        .map(|c| if c.is_control() || turns(c) { ' ' } else { c })
        .collect()
}

/// What every refusal of the reader begins with: the reader's own words do (`fbx.rs`), and the words of a child the
/// file broke are made to, so that no text of the child's is shown as if the studio said it of something else.
const ABOUT: &str = "FBX model: ";

/// The child's refusal as it is shown: [`plain`], and about the `.fbx` whatever the child wrote.
fn refusal(said: &str) -> String {
    let said = plain(said);
    if said.starts_with(ABOUT) {
        said
    } else {
        format!("{ABOUT}{said}")
    }
}

/// One `.fbx` is read at a time in this process: two children of the one profile could reach each other.
static ONE_AT_A_TIME: std::sync::Mutex<()> = std::sync::Mutex::new(());

/// Whether `name` is a picture's own file name: no folder, no drive, no stream, no device, and a picture's ending.
/// The honest reader asks by the last part of the path the `.fbx` names (`fbx.rs` `file_name`); anything else is a
/// child the file broke, asking for what is not its to have.
fn picture_name(name: &str) -> bool {
    let bare = !name.is_empty()
        && !name.contains(['/', '\\', ':'])
        && !name.chars().any(char::is_control)
        && !name.ends_with(['.', ' ']);
    let Some((stem, ending)) = name.rsplit_once('.') else {
        return false;
    };
    let first = stem
        .split('.')
        .next()
        .unwrap_or(stem)
        .trim_end()
        .to_ascii_lowercase();
    let numbered = |port: &str| {
        (first.strip_prefix(port))
            .is_some_and(|n| n.len() == 1 && n.chars().all(|c| c.is_ascii_digit()))
    };
    let device = DEVICE_NAMES.contains(&first.as_str()) || numbered("com") || numbered("lpt");
    bare && !stem.is_empty()
        && !device
        && PICTURE_ENDINGS.contains(&ending.to_ascii_lowercase().as_str())
}

/// The parent's half: greets the child, gives it `bytes`, answers its reads through `open`, takes its answer.
fn serve(
    to: &mut impl Write,
    from: &mut impl Read,
    bytes: &[u8],
    open: &mut Open,
    most: usize,
) -> io::Result<Said> {
    let (_, hello) = read_frame(from, |tag| (tag == HELLO).then_some(8))?;
    if hello.len() != 8 || hello[..4] != MAGIC[..] {
        return Err(bad("the reader did not introduce itself"));
    }
    if hello[4..] != VERSION.to_le_bytes() {
        return Err(bad(
            "the reader is of another build of the studio: restart the studio",
        ));
    }
    write_frame(to, FILE, &[bytes])?;
    let mut reads = 0usize;
    let mut read_bytes = 0u64;
    loop {
        let (tag, body) = read_frame(from, |tag| match tag {
            READ => Some(MAX_NAME),
            DONE => Some(4 + MAX_NOTES * (4 + MAX_NOTE) + most.min(MAX_GLB_BYTES)),
            FAIL => Some(MAX_MESSAGE),
            _ => None,
        })?;
        match tag {
            DONE => return done(body, most).map(Ok),
            FAIL => return Ok(Err(refusal(text(&body)?))),
            _ => {}
        }
        reads += 1;
        if reads > MAX_READS {
            return Err(bad("more pictures asked for than a file names"));
        }
        let name = text(&body)?;
        if !picture_name(name) {
            // Not asked of `open` at all: a broken child gets no file of the user's by naming it.
            write_frame(to, NONE, &[&[UNREADABLE], NOT_A_PICTURE.as_bytes()])?;
            continue;
        }
        match open(name) {
            Ok(data) if data.len() as u64 <= MAX_SIDE_FILE_BYTES => {
                read_bytes += data.len() as u64;
                if read_bytes > MAX_READ_BYTES {
                    return Err(bad("more picture data asked for than one model holds"));
                }
                write_frame(to, DATA, &[&data])?
            }
            Ok(_) => {
                let why = format!(
                    "it is larger than {} MiB",
                    MAX_SIDE_FILE_BYTES / 1024 / 1024
                );
                write_frame(to, NONE, &[&[UNREADABLE], why.as_bytes()])?;
            }
            Err(e) => {
                let kind = if e.kind() == ErrorKind::NotFound {
                    NOT_FOUND
                } else {
                    UNREADABLE
                };
                let why = e.to_string();
                write_frame(to, NONE, &[&[kind], cut(&why, MAX_MESSAGE - 1).as_bytes()])?;
            }
        }
    }
}

/// The child's half: greets, takes the file, reads it with its pictures asked of the parent, and answers.
fn host(r: &mut impl Read, w: &mut impl Write) -> io::Result<()> {
    write_frame(w, HELLO, &[MAGIC, &VERSION.to_le_bytes()])?;
    // One byte over the limit still arrives, so the reader's own refusal of a file too large is the one said.
    let (_, file) = read_frame(r, |tag| (tag == FILE).then_some(MAX_FBX_BYTES as usize + 1))?;
    let made = {
        let mut open = |name: &str| -> io::Result<Vec<u8>> {
            write_frame(w, READ, &[cut(name, MAX_NAME).as_bytes()])?;
            let (tag, body) = read_frame(r, |tag| match tag {
                DATA => Some(MAX_SIDE_FILE_BYTES as usize),
                NONE => Some(MAX_MESSAGE),
                _ => None,
            })?;
            if tag == DATA {
                return Ok(body);
            }
            let (kind, why) = body.split_first().ok_or_else(|| bad("an empty refusal"))?;
            let why = text(why)?.to_owned();
            Err(match *kind {
                NOT_FOUND => io::Error::new(ErrorKind::NotFound, why),
                _ => io::Error::other(why),
            })
        };
        fbx::to_glb(&file, &mut open)
    };
    match made {
        Ok(made) => {
            let notes: Vec<&str> = (made.notes.iter().take(MAX_NOTES))
                .map(|n| cut(n, MAX_NOTE))
                .collect();
            let mut head = (notes.len() as u32).to_le_bytes().to_vec();
            for note in &notes {
                head.extend_from_slice(&(note.len() as u32).to_le_bytes());
                head.extend_from_slice(note.as_bytes());
            }
            write_frame(w, DONE, &[&head, &made.glb])
        }
        Err(e) => write_frame(w, FAIL, &[cut(&e.to_string(), MAX_MESSAGE).as_bytes()]),
    }
}

/// stdin and stdout as they are, unbuffered: Rust's stdout scans what it is given for line ends.
#[cfg(windows)]
fn pipes() -> io::Result<(std::fs::File, std::fs::File)> {
    use std::fs::File;
    use std::os::windows::io::AsHandle;
    let r = io::stdin().as_handle().try_clone_to_owned()?;
    let w = io::stdout().as_handle().try_clone_to_owned()?;
    Ok((File::from(r), File::from(w)))
}

/// The child's `main`: reads the one file it is given and ends. 0 when it answered (a file it refuses is an answer),
/// 3 when the pipe or the parent broke off.
pub fn host_main() -> i32 {
    #[cfg(windows)]
    let done = pipes().and_then(|(mut r, mut w)| host(&mut r, &mut w));
    #[cfg(not(windows))]
    let done = host(&mut io::stdin(), &mut io::stdout());
    match done {
        Ok(()) => 0,
        // A frame its memory cap could not hold: the child ends as any allocation that failed ends it, which is how
        // the parent knows the cap was the reason.
        Err(e) if e.kind() == ErrorKind::OutOfMemory => {
            std::alloc::handle_alloc_error(std::alloc::Layout::new::<u8>())
        }
        Err(_) => 3,
    }
}

/// Whether `exe` lies in a Program Files folder, which every AppContainer may read and run from already.
fn in_program_files(exe: &Path) -> bool {
    ["ProgramFiles", "ProgramFiles(x86)", "ProgramW6432"]
        .iter()
        .filter_map(std::env::var_os)
        .any(|dir| !dir.is_empty() && exe.starts_with(dir))
}

fn not_started(why: impl std::fmt::Display) -> FormatError {
    FormatError::invalid(format!(
        "FBX model: the reader could not start, and an .fbx is never read in the studio's own process ({why}). \
         A .glb of the same model can be used instead"
    ))
}

/// The `.fbx` `bytes` as a `.glb`, read in a jailed child of `host`; the pictures it does not keep are read through
/// `open` by their file names, here in the parent. If the child cannot start, the file is refused with the reason:
/// it is never read in this process instead.
pub fn to_glb(host: &FbxHost, bytes: &[u8], open: &mut Open) -> Result<FromFbx> {
    if bytes.len() as u64 > MAX_FBX_BYTES {
        return Err(FormatError::invalid(format!(
            "FBX model: the file is larger than {} MiB",
            MAX_FBX_BYTES / 1024 / 1024
        )));
    }
    // The next read waits for this one; a read that panicked held nothing the next one needs.
    let _one = ONE_AT_A_TIME
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner);
    // Ending the child closes its pipe ends, which ends a pending read; a read that lives on is cancelled too. Without
    // the means to cancel, a read could outlive the deadline: then no child is started.
    let canceller = studio_jail::IoCanceller::for_current_thread().map_err(|e| {
        not_started(format_args!(
            "a read of it could not be stopped at its deadline: {e}"
        ))
    })?;
    let profile = profile::ensure(&host.profile).map_err(|e| {
        not_started(format_args!(
            "its AppContainer profile could not be made: {e}"
        ))
    })?;
    // Program Files refuses the grant and needs none.
    let grant = if in_program_files(&host.exe) {
        None
    } else {
        profile.grant_read_execute(&host.exe).err()
    };
    let limits = studio_jail::Limits {
        memory: host.memory.unwrap_or(HOST_MEMORY),
        cpu_time: None,
    };
    let mut child = studio_jail::spawn(&host.exe, &[HOST_ARG], &limits, &profile).map_err(|e| {
        let also = grant.map_or(String::new(), |g| {
            format!("; letting it run the exe failed too: {g}")
        });
        not_started(format_args!("{e}{also}"))
    })?;
    let (Some(mut stdin), Some(mut stdout)) = (child.stdin.take(), child.stdout.take()) else {
        return Err(FormatError::invalid(STOPPED));
    };
    let deadline = host.deadline.unwrap_or(DEADLINE);
    let timed_out = AtomicBool::new(false);
    let said = std::thread::scope(|s| {
        let (tx, rx) = mpsc::channel::<()>();
        let (child, timed_out, canceller) = (&child, &timed_out, &canceller);
        s.spawn(move || {
            if rx.recv_timeout(deadline) == Err(RecvTimeoutError::Timeout) {
                timed_out.store(true, Ordering::SeqCst);
                let _ = child.terminate();
                while rx.recv_timeout(CANCEL_EVERY) == Err(RecvTimeoutError::Timeout) {
                    canceller.cancel();
                }
            }
        });
        let said = serve(&mut stdin, &mut stdout, bytes, open, host.most);
        drop(tx);
        said
    });
    match said {
        Ok(Ok(made)) => Ok(made),
        Ok(Err(why)) => Err(FormatError::invalid(why)),
        Err(_) if timed_out.load(Ordering::SeqCst) => Err(FormatError::invalid(format!(
            "FBX model: reading it took longer than {} seconds and was stopped",
            deadline.as_secs()
        ))),
        Err(e) => {
            // What the parent itself found wrong is said as it is; a pipe that closed is the child dying.
            if e.kind() == ErrorKind::OutOfMemory {
                let _ = child.terminate();
                return Err(FormatError::invalid(
                    "FBX model: the studio has no memory left to take the model back; nothing was taken from the file",
                ));
            }
            if e.kind() == ErrorKind::InvalidData {
                let _ = child.terminate();
                return Err(FormatError::invalid(format!(
                    "FBX model: {e}; nothing was taken from the file"
                )));
            }
            let exit = child.exit(Some(EXIT_GRACE)).ok().flatten();
            let _ = child.terminate();
            Err(FormatError::invalid(match exit {
                Some(Exit::MemoryLimit) => MEMORY,
                _ => STOPPED,
            }))
        }
    }
}

#[cfg(test)]
#[path = "fbx_host_tests.rs"]
mod tests;

/// Removes the reader's AppContainer profile (the uninstaller, beside the script host's).
pub fn cleanup() -> io::Result<()> {
    profile::remove(PROFILE)
}
