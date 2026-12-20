//! The game view service: one view tool at a time, started through
//! [`crate::process::spawn_piped`] with `--hardware`, spoken to in the view protocol ([`super::protocol`]), stopped by
//! its PID.
//!
//! - One reader thread per tool reads its stdout in order: the hello; each answer, handed to the request awaiting its
//!   `n` (any other is dropped); each frame, passed to the [`FrameSink`] as exactly one `show` (it names the newest
//!   revision sent) or `skip` (any other: its slot still goes back to the tool). The answer to `size` opens the
//!   new frames right there, before any later frame is read.
//! - A request waits 5 s for its answer (`open` 30 s); then the tool is killed and `stopped` said.
//!   [`Service::stop`] says `bye`, closes the tool's input, gives it 2 s, then kills it by its PID.
//! - `game-view-state`: `starting` (a tool starts for a revision), `ready` (the first frame of the newest revision is
//!   shown), `updating` (an `open` went to the running tool), `stopped` (with the reason, unless the studio stopped it
//!   with none; said once per tool, and marked in the studio's log, its Output panel).
//! - An old client being saved ([`Service::saving`]) is opened by no start until its save is done.
//! - An `open`'s `world` goes only to a tool whose hello says `world`; [`Service::reload`] sends a page's
//!   edits to the tool of its own start only, showing its map, and never while its client is being saved.
//! - A page's monsters and NPCs, and the tool's events of its start's lists ([`super::actors`]). Frames keep the
//!   open's revision.

use std::ffi::OsString;
use std::io::{BufRead, BufReader, Write};
use std::path::{Path, PathBuf};
use std::process::ChildStdout;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::mpsc::{self, RecvTimeoutError};
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};
use std::time::{Duration, Instant};

use serde::Serialize;
use studio_view::{Rect, ViewError};

use super::actors::{ActorEvents, Lists};
use super::data_root::StandIn;
use super::protocol::{
    About, ActorsDone, Answer, Counters, Event, Frame, Hello, Op, OpenArgs, Request,
};
use crate::error::{CommandError, CommandResult};
use crate::process::{PipedChild, spawn_piped};
use crate::state::AppState;

/// How long an answer (but `open`'s and `look`'s), the hello and `--about` are waited for.
pub(super) const ANSWER: Duration = Duration::from_secs(5);
/// How long `open`'s answer is waited for: a first load of a real map can be slow. `look`'s too: between
/// Original and Modern the tool loads an old client's map again.
pub(super) const OPEN_ANSWER: Duration = Duration::from_secs(30);
/// How long a tool told `bye` has to end before it is killed.
const BYE: Duration = Duration::from_secs(2);
const ENDED: &str = "The view tool stopped";
/// What a page's edits get from a tool whose hello does not say `world` (one from before).
pub const OLD_TOOL: &str = "This view tool draws the client as saved, without your edits: update the view tool to see \
     them.";
/// Edits for a start the running tool no longer shows.
pub const NOT_THIS_START: &str =
    "These edits were for a game view that is no longer shown: nothing was sent.";
/// Tests: the fake tool's `<behaviour> <mode>`, in its environment ([`super::tests`]).
#[cfg(test)]
pub(super) const FAKE: &str = "STUDIO_GAME_VIEW_FAKE";

/// Where the tool's frames go: in the studio, the compositor on its own thread behind this (it is not `Send`).
pub trait FrameSink: Send {
    fn show(&mut self, slot: u8) -> Result<(), ViewError>;
    /// Gives the slot back to the tool without showing it.
    fn skip(&mut self, slot: u8) -> Result<(), ViewError>;
    fn open(&mut self, child: isize, handles: [u64; 2], w: u32, h: u32) -> Result<(), ViewError>;
    fn place(&mut self, r: Rect) -> Result<(), ViewError>;
    /// The adapter the tool draws on (its hello's LUID), told once, before anything else.
    fn adapter(&mut self, _luid: u64) -> Result<(), ViewError> {
        Ok(())
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum ViewState {
    Starting,
    Ready,
    Updating,
    Stopped,
}

/// The `game-view-state` event.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct GameViewState {
    pub state: ViewState,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub reason: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub revision: Option<u64>,
    /// What the tool measured of its last frame. An event that carries them says `ready` (a frame of the newest
    /// revision is shown, and they are of that picture) and names no revision: it is no news of a start or a reload.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub counters: Option<GameViewCounters>,
}

/// The tool's counters as the page hears them: the tool's own ([`Counters`], each under its name, one it did not
/// measure left out) and the page's start they are of.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
pub struct GameViewCounters {
    pub start: u64,
    #[serde(flatten)]
    pub counters: Counters,
}

/// How long the answer to `op` is waited for.
pub(super) fn answer_limit(op: &Op) -> Duration {
    match op {
        Op::Open(_) | Op::Look(_) => OPEN_ANSWER,
        _ => ANSWER,
    }
}

/// Sends one `game-view-state` event.
pub type Events = Arc<dyn Fn(GameViewState) + Send + Sync>;

pub struct Service {
    events: Events,
    /// The `game-view-actors` events.
    pub(super) actor_events: ActorEvents,
    pub(super) running: Mutex<Option<Running>>,
    /// The data.sah of each old client being saved now ([`Service::saving`]).
    saving: Mutex<Vec<PathBuf>>,
    #[cfg(test)]
    pub(super) fake: Option<&'static str>,
}

/// The running tool.
pub(super) struct Running {
    tool: PipedChild,
    pub(super) hello: Hello,
    /// Until [`greet`] reads it.
    hello_rx: Option<mpsc::Receiver<Hello>>,
    path: PathBuf,
    /// The source of the map it shows (its last `open` answered), whose files it may hold: through a stand-in pair, the
    /// client the pair stands for.
    source: Option<PathBuf>,
    /// The map its last `open` answered shows.
    pub(super) map: Option<u16>,
    /// The revision of the last start it answered: a page's edits name it.
    pub(super) start: u64,
    /// The last `n` sent.
    n: u32,
    /// The frames' size once the tool made them.
    size: Option<(u32, u32)>,
    pub(super) link: Arc<Link>,
    /// The stand-in pair of the map it shows, held by the tool as the client's files are: after `tool`, so it goes
    /// only once the tool has ended, or with the next open answered, as the tool lets go of it then.
    stand_in: Option<Arc<StandIn>>,
}

/// An old client being saved ([`Service::saving`]); dropped when its save is done.
pub struct Saving<'a> {
    service: &'a Service,
    sah: PathBuf,
}

impl Drop for Saving<'_> {
    fn drop(&mut self) {
        let mut saving = lock(&self.service.saving);
        if let Some(at) = saving.iter().position(|sah| *sah == self.sah) {
            saving.remove(at);
        }
    }
}

/// What the reader thread shares with the requests.
pub(super) struct Link {
    events: Events,
    actor_events: ActorEvents,
    /// The lists of the start the tool shows.
    pub(super) lists: Mutex<Lists>,
    /// The tool's process handle, for its frames' NT handles: used only through the sink, which is taken before the
    /// handle is let go.
    process: isize,
    pid: u32,
    awaited: Mutex<Option<Awaited>>,
    revisions: Mutex<Revisions>,
    sink: Mutex<Option<Box<dyn FrameSink>>>,
    /// `stopped` was said.
    said: AtomicBool,
    /// The start whose picture the tool's counters are of.
    counted: AtomicU64,
}

struct Awaited {
    n: u32,
    /// A `size` request's size: its answer opens the frames.
    size: Option<(u32, u32)>,
    /// An `open`'s revisions before it: a refused open leaves the tool on its map, whose frames show again.
    before: Option<Revisions>,
    /// An `actors` request's list: its answer, echoing it, makes it accepted.
    list: Option<u32>,
    to: mpsc::Sender<CommandResult<Answer>>,
}

#[derive(Clone, Copy)]
struct Revisions {
    /// The revision of the last `open` sent.
    newest: u64,
    /// `ready` was said for it.
    ready: bool,
}

pub(super) fn lock<T: ?Sized>(mutex: &Mutex<T>) -> MutexGuard<'_, T> {
    mutex.lock().unwrap_or_else(PoisonError::into_inner)
}

pub(super) fn ended() -> CommandError {
    CommandError::new("stopped", ENDED)
}

fn view_error(e: ViewError) -> CommandError {
    CommandError::new("io", e.to_string())
}

pub(super) fn refused(words: &str) -> CommandError {
    CommandError::new("refused", words)
}

#[cfg(windows)]
fn process_handle(child: &std::process::Child) -> isize {
    use std::os::windows::io::AsRawHandle as _;
    child.as_raw_handle() as isize
}

#[cfg(not(windows))]
fn process_handle(_child: &std::process::Child) -> isize {
    0
}

impl Service {
    pub fn new(events: Events) -> Self {
        Self {
            events,
            actor_events: Arc::new(|_| {}),
            running: Mutex::new(None),
            saving: Mutex::new(Vec::new()),
            #[cfg(test)]
            fake: None,
        }
    }

    /// Opens `args` in the view tool, starting `tool` when none runs (`starting`; the picture is made on the hello's
    /// adapter through `sink`). A running tool is sent the `open` (`updating`) and `sink` is not used. Returns the tool's hello.
    pub fn start(
        &self,
        state: &AppState,
        tool: &Path,
        args: OpenArgs,
        sink: Box<dyn FrameSink>,
    ) -> CommandResult<Hello> {
        let revision = args.revision;
        let mut open = Op::Open(args);
        if let Some(words) = open.unsendable() {
            return Err(refused(words));
        }
        let mut running = lock(&self.running);
        // A tool would hold a client being saved open against the save's write.
        if let Op::Open(args) = &open
            && self.is_saving(args.shown())
        {
            return Err(CommandError::new("conflict", super::BEING_SAVED));
        }
        // A tool started from another path than the one Settings names now goes; the named one starts.
        if let Some(other) = running.take_if(|run| run.path != tool) {
            other.link.stop(None);
            end(other, true);
        }
        // A tool that died has said `stopped` a moment before Windows calls its process ended.
        let usable = |run: &mut Running| !run.link.said.load(Ordering::SeqCst) && run.alive();
        if running.as_mut().is_some_and(usable) {
            let hello = running
                .as_ref()
                .map(|run| run.hello.clone())
                .ok_or_else(ended)?;
            drawn_by(&mut open, &hello);
            self.say(ViewState::Updating, None, Some(revision));
            // The tool's counters are this start's from its first frame on (none are passed on before it); the
            // start before's again when the tool refuses this one and stays on its map.
            let counted =
                |run: &Running, start: u64| run.link.counted.swap(start, Ordering::SeqCst);
            let before = running.as_ref().map(|run| counted(run, revision));
            if let Err(e) = self.ask(&mut running, open) {
                if let (Some(run), Some(before)) = (running.as_ref(), before) {
                    counted(run, before);
                }
                return Err(e);
            }
            if let Some(run) = running.as_mut() {
                run.start = revision;
                *lock(&run.link.lists) = Lists::new(revision);
            }
            return Ok(hello);
        }
        // A tool that ended by itself (`stopped` was said): forgotten.
        if let Some(gone) = running.take() {
            end(gone, false);
        }
        self.say(ViewState::Starting, None, Some(revision));
        let mut run = match self.launch(state, tool, "--hardware") {
            Ok(child) => self.begin(child, tool, revision, sink),
            Err(e) => {
                self.say(ViewState::Stopped, Some(e.message.clone()), None);
                return Err(e);
            }
        };
        if let Err(words) = greet(&mut run) {
            run.link.stop(Some(&words));
            end(run, false);
            return Err(CommandError::new("stopped", words));
        }
        let hello = run.hello.clone();
        drawn_by(&mut open, &hello);
        *running = Some(run);
        match self.ask(&mut running, open) {
            Ok(_) => Ok(hello),
            Err(e) => {
                // The open was refused or never answered: nothing to show.
                if let Some(run) = running.take() {
                    run.link.stop(Some(&e.message));
                    end(run, false);
                }
                Err(e)
            }
        }
    }

    /// One request and its answer, in 5 s (`open` 30 s); then the tool is killed and `stopped` said. A refusal comes
    /// back in the tool's words. An `open` says `updating`.
    pub fn request(&self, op: Op) -> CommandResult<Answer> {
        if let Some(words) = op.refusal() {
            return Err(refused(&words));
        }
        let mut running = lock(&self.running);
        if let (Op::Open(open), Some(_)) = (&op, running.as_ref()) {
            self.say(ViewState::Updating, None, Some(open.revision));
        }
        self.ask(&mut running, op)
    }

    /// `args` opened again with the edited world file `world` makes (none: the client as saved) in
    /// the tool of the page's start `start`, still showing `args`' source and map, which keeps its camera and look.
    /// Refused, with no file made and nothing sent, for another start's tool, another map, a client being saved
    /// or a tool whose hello does not say `world`. The file is kept until the open's answer (or its end). A client shown
    /// through a stand-in pair is opened through that same pair.
    pub fn reload<W: AsRef<Path>>(
        &self,
        start: u64,
        mut args: OpenArgs,
        world: impl FnOnce() -> CommandResult<Option<W>>,
    ) -> CommandResult<Answer> {
        if let Some(words) = Op::Open(args.clone()).unsendable() {
            return Err(refused(words));
        }
        let mut running = lock(&self.running);
        if !running.as_mut().is_some_and(Running::alive) {
            return Err(ended());
        }
        let run = running.as_ref().ok_or_else(ended)?;
        let shown = run.map == Some(args.map) && run.source.as_ref() == Some(&args.source);
        if run.start != start || !shown {
            return Err(CommandError::new("conflict", NOT_THIS_START));
        }
        if !run.hello.world {
            return Err(refused(OLD_TOOL));
        }
        if self.is_saving(&args.source) {
            return Err(CommandError::new("conflict", super::BEING_SAVED));
        }
        // A client under `data\` opens again through the pair the tool holds, the same path, so it keeps its camera
        // (the tool compares the source).
        if let Some(pair) = &run.stand_in {
            args.source = pair.sah();
            args.stand_in = Some(Arc::clone(pair));
        }
        let world = world()?;
        args.world = world.as_ref().map(|w| w.as_ref().to_path_buf());
        self.say(ViewState::Updating, None, Some(args.revision));
        let answer = self.ask(&mut running, Op::Open(args));
        drop(world);
        answer
    }

    /// The page's box, in device pixels: the picture's place first (so no frame is shown elsewhere), then for a new
    /// size the tool's `size`, whose answer opens the new frames.
    pub fn place(&self, rect: Rect) -> CommandResult<()> {
        let mut running = lock(&self.running);
        let run = running.as_mut().ok_or_else(ended)?;
        lock(&run.link.sink)
            .as_mut()
            .ok_or_else(ended)?
            .place(rect)
            .map_err(view_error)?;
        let size = (rect.width, rect.height);
        if run.size == Some(size) {
            return Ok(());
        }
        self.ask(
            &mut running,
            Op::Size {
                width: size.0,
                height: size.1,
            },
        )?;
        if let Some(run) = running.as_mut() {
            run.size = Some(size);
        }
        Ok(())
    }

    /// Says `bye`, closes the tool's input, gives it 2 s, then kills it by its PID; `stopped` is said with no reason.
    pub fn stop(&self) {
        let Some(run) = lock(&self.running).take() else {
            return;
        };
        run.link.stop(None);
        end(run, true);
    }

    /// Stops the running tool when the source of the map it shows is one `holds` names: `stopped` is said with
    /// `reason`, which the page shows. Whether it was stopped.
    pub fn stop_showing(&self, holds: impl Fn(&Path) -> bool, reason: &str) -> bool {
        let mut running = lock(&self.running);
        let shows = |run: &mut Running| run.source.as_deref().is_some_and(&holds) && run.alive();
        let Some(run) = running.take_if(shows) else {
            return false;
        };
        drop(running);
        run.link.stop(Some(reason));
        end(run, true);
        true
    }

    /// Marks the old client whose index is `sah` as being saved until the answer is dropped: no start opens it meanwhile
    /// ([`super::BEING_SAVED`]). Marked under the slot's lock, so a start that took the slot first has
    /// its tool shown (and the save's stop before its write then finds it), and one after it sees the mark.
    pub fn saving(&self, sah: &Path) -> Saving<'_> {
        let _slot = lock(&self.running);
        lock(&self.saving).push(sah.to_path_buf());
        Saving {
            service: self,
            sah: sah.to_path_buf(),
        }
    }

    /// Whether `source` holds an old client being saved now ([`Self::saving`]).
    pub fn is_saving(&self, source: &Path) -> bool {
        lock(&self.saving)
            .iter()
            .any(|sah| super::holds(source, sah))
    }

    /// The running tool's hello and path.
    pub fn running(&self) -> Option<(Hello, PathBuf)> {
        let mut running = lock(&self.running);
        let run = running.as_mut()?;
        run.alive().then(|| (run.hello.clone(), run.path.clone()))
    }

    /// The build name `tool --about` gives; `None` when it names none in 5 s.
    pub fn about(&self, state: &AppState, tool: &Path) -> Option<String> {
        let mut child = self.launch(state, tool, "--about").ok()?;
        let stdout = child.child.stdout.take()?;
        let (to, about) = mpsc::channel();
        std::thread::spawn(move || {
            let mut lines = BufReader::new(stdout).lines().map_while(Result::ok);
            let _ = to.send(lines.find_map(|line| serde_json::from_str::<About>(&line).ok()));
        });
        let about = about.recv_timeout(ANSWER).ok().flatten();
        drop(child);
        about.map(|about| about.build)
    }

    fn say(&self, state: ViewState, reason: Option<String>, revision: Option<u64>) {
        (self.events)(GameViewState {
            state,
            reason,
            revision,
            counters: None,
        });
    }

    fn launch(&self, state: &AppState, tool: &Path, mode: &str) -> CommandResult<PipedChild> {
        #[cfg(test)]
        if let Some(behaviour) = self.fake {
            let fake = format!("{behaviour} {mode}");
            let args =
                ["game_view::tests::fake_tool", "--exact", "--nocapture"].map(OsString::from);
            return spawn_piped(state, tool, &args, &[(FAKE, &fake)]);
        }
        let args = [super::WORLD_VIEW_ARG, mode].map(OsString::from);
        spawn_piped(state, tool, &args, &[])
    }

    /// The tool just started, with its reader thread.
    fn begin(
        &self,
        mut tool: PipedChild,
        path: &Path,
        revision: u64,
        sink: Box<dyn FrameSink>,
    ) -> Running {
        let link = Arc::new(Link {
            events: self.events.clone(),
            actor_events: self.actor_events.clone(),
            lists: Mutex::new(Lists::new(revision)),
            process: process_handle(&tool.child),
            pid: tool.pid(),
            awaited: Mutex::new(None),
            revisions: Mutex::new(Revisions {
                newest: revision,
                ready: false,
            }),
            sink: Mutex::new(Some(sink)),
            said: AtomicBool::new(false),
            counted: AtomicU64::new(revision),
        });
        let (to, hello) = mpsc::channel();
        if let Some(stdout) = tool.child.stdout.take() {
            let link = link.clone();
            // The reader logs where its caller logs.
            let dispatch = tracing::dispatcher::get_default(Clone::clone);
            std::thread::spawn(move || {
                tracing::dispatcher::with_default(&dispatch, || read(stdout, &link, to));
            });
        }
        Running {
            tool,
            hello: Hello::default(),
            hello_rx: Some(hello),
            path: path.to_path_buf(),
            source: None,
            map: None,
            start: revision,
            n: 0,
            size: None,
            link,
            stand_in: None,
        }
    }

    /// Sends `op` and waits for its answer. A tool that does not answer in time ([`answer_limit`]) is killed and
    /// `stopped` said; one that ended is forgotten.
    pub(super) fn ask(&self, running: &mut Option<Running>, op: Op) -> CommandResult<Answer> {
        let run = running.as_mut().ok_or_else(ended)?;
        let limit = answer_limit(&op);
        // A stand-in pair lives until the answer: dropped then, or kept while the tool shows it.
        let shown = match &op {
            Op::Open(open) => Some((open.shown().to_path_buf(), open.map, open.stand_in.clone())),
            _ => None,
        };
        let waited = run.send(op).map(|answer| answer.recv_timeout(limit));
        match waited {
            Ok(Ok(answer)) => {
                if let (Ok(_), Some((source, map, stand_in))) = (&answer, shown) {
                    run.source = Some(source);
                    run.map = Some(map);
                    run.stand_in = stand_in;
                }
                answer
            }
            Ok(Err(RecvTimeoutError::Timeout)) => {
                let hung = format!(
                    "The view tool did not answer in {} s, so it was stopped",
                    limit.as_secs()
                );
                if let Some(run) = running.take() {
                    run.link.stop(Some(&hung));
                    end(run, false);
                }
                Err(CommandError::new("stopped", hung))
            }
            Ok(Err(RecvTimeoutError::Disconnected)) | Err(_) => {
                if let Some(run) = running.take() {
                    run.link.stop(Some(ENDED));
                    end(run, false);
                }
                Err(ended())
            }
        }
    }
}

/// Lets the tool go: the picture first (no frame call runs after), then, when `polite`, `bye` and the end of its
/// input with 2 s to end, then the process (killed by its PID if it still runs, and forgotten).
fn end(mut run: Running, polite: bool) {
    drop(lock(&run.link.sink).take());
    if polite {
        run.n = run.n.checked_add(1).unwrap_or(1);
        let bye = serde_json::to_string(&Request {
            n: run.n,
            op: Op::Bye,
        });
        if let (Some(mut stdin), Ok(bye)) = (run.tool.child.stdin.take(), bye) {
            let _ = writeln!(stdin, "{bye}").and_then(|()| stdin.flush());
        }
        let until = Instant::now() + BYE;
        while run.alive() && Instant::now() < until {
            std::thread::sleep(Duration::from_millis(20));
        }
    }
}

/// An `open`'s `world` is sent only to a tool whose hello says it draws it.
fn drawn_by(open: &mut Op, hello: &Hello) {
    if let Op::Open(args) = open
        && !hello.world
    {
        args.world = None;
    }
}

/// Waits for the hello: protocol version 1, an adapter, and the picture made on it.
fn greet(run: &mut Running) -> Result<(), String> {
    let Some(hello) = run.hello_rx.take() else {
        return Err(ENDED.to_owned());
    };
    let hello = match hello.recv_timeout(ANSWER) {
        Ok(hello) => hello,
        Err(RecvTimeoutError::Timeout) => {
            return Err("The view tool did not say hello in 5 s, so it was stopped".to_owned());
        }
        Err(RecvTimeoutError::Disconnected) => {
            return Err("The view tool stopped before it said hello".to_owned());
        }
    };
    if hello.version != 1 {
        return Err(format!(
            "The view tool speaks protocol version {}; this studio speaks version 1",
            hello.version
        ));
    }
    let luid = hello
        .luid()
        .ok_or_else(|| format!("The view tool named no adapter: {}", hello.luid))?;
    lock(&run.link.sink)
        .as_mut()
        .ok_or_else(|| ENDED.to_owned())?
        .adapter(luid)
        .map_err(|e| e.to_string())?;
    run.hello = hello;
    Ok(())
}

impl Running {
    pub(super) fn alive(&mut self) -> bool {
        matches!(self.tool.child.try_wait(), Ok(None))
    }

    /// Writes `op` under the next `n`, awaited before it is written; an `open` makes its revision the newest.
    fn send(&mut self, op: Op) -> CommandResult<mpsc::Receiver<CommandResult<Answer>>> {
        // n 0 is the tool's own "not a request".
        self.n = self.n.checked_add(1).unwrap_or(1);
        let size = match &op {
            Op::Size { width, height } => Some((*width, *height)),
            _ => None,
        };
        let list = match &op {
            Op::Actors { list, .. } => Some(*list),
            _ => None,
        };
        let before = match &op {
            Op::Open(open) => Some(std::mem::replace(
                &mut *lock(&self.link.revisions),
                Revisions {
                    newest: open.revision,
                    ready: false,
                },
            )),
            _ => None,
        };
        let line = serde_json::to_string(&Request { n: self.n, op })?;
        let (to, answer) = mpsc::channel();
        *lock(&self.link.awaited) = Some(Awaited {
            n: self.n,
            size,
            before,
            list,
            to,
        });
        let stdin = self.tool.child.stdin.as_mut().ok_or_else(ended)?;
        writeln!(stdin, "{line}")
            .and_then(|()| stdin.flush())
            .map_err(|_| ended())?;
        Ok(answer)
    }
}

impl Link {
    /// Says `stopped` once, and marks it in the studio's log.
    pub(super) fn stop(&self, reason: Option<&str>) {
        if !self.said.swap(true, Ordering::SeqCst) {
            match reason {
                Some(why) => tracing::warn!("the view tool (pid {}) stopped: {why}", self.pid),
                None => tracing::info!("the view tool (pid {}) was stopped", self.pid),
            }
            (self.events)(GameViewState {
                state: ViewState::Stopped,
                reason: reason.map(str::to_owned),
                revision: None,
                counters: None,
            });
        }
    }

    /// To the request awaiting its `n`; any other answer is dropped.
    fn answer(&self, answer: Answer) {
        let awaited = {
            let mut awaited = lock(&self.awaited);
            match awaited.take() {
                Some(waiting) if waiting.n == answer.n => waiting,
                other => {
                    *awaited = other;
                    tracing::debug!("game view: answer {} was not awaited; dropped", answer.n);
                    return;
                }
            }
        };
        let result = match (answer.ok, awaited.size) {
            (false, _) => {
                if let Some(before) = awaited.before {
                    *lock(&self.revisions) = before;
                }
                Err(refused(answer.error.as_deref().unwrap_or("refused")))
            }
            (true, Some((w, h))) => self.open_frames(&answer, w, h).map(|()| answer),
            // An `actors` list is accepted here, before its event is read.
            (true, None) => {
                if let Some(list) = awaited.list
                    && answer.fields.get("list").and_then(|l| l.as_u64()) == Some(list.into())
                {
                    lock(&self.lists).accepted(list);
                }
                Ok(answer)
            }
        };
        let _ = awaited.to.send(result);
    }

    /// The frames a `size` answer names, opened before any later line is read.
    fn open_frames(&self, answer: &Answer, w: u32, h: u32) -> CommandResult<()> {
        let pid: u32 = answer.field("pid")?;
        let handles: [u64; 2] = answer.field("handles")?;
        if pid != self.pid {
            return Err(CommandError::new(
                "invalid_data",
                format!(
                    "the view tool's frames are in process {pid}, not in the tool ({})",
                    self.pid
                ),
            ));
        }
        lock(&self.sink)
            .as_mut()
            .ok_or_else(ended)?
            .open(self.process, handles, w, h)
            .map_err(view_error)
    }

    /// An installed list's event, to the page when the list was accepted in this start.
    fn installed(&self, done: ActorsDone) {
        let installed = lock(&self.lists).installed(done);
        if let Some(installed) = installed {
            (self.actor_events)(installed);
        }
    }

    /// Exactly one `show` (the newest revision) or `skip` (any other: an older one, or the map before).
    fn frame(&self, frame: Frame) {
        let newest = lock(&self.revisions).newest;
        {
            let mut sink = lock(&self.sink);
            let Some(sink) = sink.as_mut() else {
                return;
            };
            if frame.revision != newest {
                if let Err(e) = sink.skip(frame.slot) {
                    tracing::debug!("game view: frame {} not given back: {e}", frame.seq);
                }
                return;
            }
            if let Err(e) = sink.show(frame.slot) {
                tracing::debug!("game view: frame {} not shown: {e}", frame.seq);
                return;
            }
        }
        let first = {
            let mut revisions = lock(&self.revisions);
            let first = revisions.newest == frame.revision && !revisions.ready;
            revisions.ready |= first;
            first
        };
        if first {
            (self.events)(GameViewState {
                state: ViewState::Ready,
                reason: None,
                revision: Some(frame.revision),
                counters: None,
            });
        }
    }

    /// The tool's counters, to the page while a frame of the newest revision is shown: they are of the picture it
    /// sees. Those of a map on its way out, or of a revision whose first frame has not come, are dropped.
    fn counters(&self, counters: Counters) {
        if !lock(&self.revisions).ready || self.said.load(Ordering::SeqCst) {
            return;
        }
        (self.events)(GameViewState {
            state: ViewState::Ready,
            reason: None,
            revision: None,
            counters: Some(GameViewCounters {
                start: self.counted.load(Ordering::SeqCst),
                counters,
            }),
        });
    }
}

/// The tool's stdout, line by line, until it ends; then whoever waits hears so at once, the picture goes, and
/// `stopped` is said unless the studio said it.
fn read(stdout: ChildStdout, link: &Link, hello: mpsc::Sender<Hello>) {
    let mut hello = Some(hello);
    for line in BufReader::new(stdout).lines().map_while(Result::ok) {
        if let Ok(event) = serde_json::from_str::<Event>(&line) {
            match event {
                Event::Hello(said) => {
                    if let Some(to) = hello.take() {
                        let _ = to.send(said);
                    }
                }
                Event::Frame(frame) => link.frame(frame),
                Event::Actors(done) => link.installed(done),
                Event::Counters(counters) => link.counters(counters),
            }
        } else if let Ok(answer) = serde_json::from_str::<Answer>(&line) {
            link.answer(answer);
        } else if !line.trim().is_empty() {
            tracing::debug!("game view: not a protocol line: {line}");
        }
    }
    drop(lock(&link.awaited).take());
    drop(lock(&link.sink).take());
    link.stop(Some(ENDED));
}
