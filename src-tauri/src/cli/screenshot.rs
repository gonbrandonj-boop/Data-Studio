//! `--screenshot <client folder>\world\<N>.wld <out.png>` or `--screenshot <data.sah | folder> <N> <out.png>`: map N
//! of a client drawn by the Game picture's own renderer and saved as a PNG, with what was done printed as JSON. The
//! renderer is this exe started as the view tool ([`crate::game_view::WORLD_VIEW_ARG`]) on the graphics card, or on
//! the processor when no card takes it, and is spoken to in the view protocol the editor speaks
//! ([`crate::game_view::protocol`]): open, size, camera, show, and, once a frame of that camera is drawn, save. The
//! camera looks at the map's first place from above and beside it (a map with no place: at its middle). The tool
//! saves into a scratch folder; the picture is read again, must be of the size asked for and of more than one
//! colour, and only then takes the name asked for, which is never a file that is there already. No file of the client
//! is written. The exit code is 1 when no picture was made.

use std::io::{BufRead as _, BufReader, Write as _};
use std::path::{Path, PathBuf};
use std::process::{Child, ChildStdin, Command, Stdio};
use std::sync::mpsc;
use std::time::{Duration, Instant};

use serde_json::{Value, json};
use studio_formats::legacy::dungeon_write;
use studio_formats::legacy::world::read_wld;
use studio_formats::legacy::world_write as ww;
use studio_formats::texture::import::{Stored, read_image};

use super::map_check::Scratch;
use super::map_cli::MOST_MAP_BYTES;
use super::source::{Source, client_of};
use crate::game_view::WORLD_VIEW_ARG;
use crate::game_view::protocol::{Answer, Event, Frame, Hello, Keys, Op, OpenArgs, Request};

pub const ARG: &str = "--screenshot";
pub const USAGE: &str = "data-studio.exe --screenshot <client folder>\\world\\<N>.wld <out.png> | --screenshot <data.sah | \
                         folder> <N> <out.png>";

/// The picture's size, in pixels.
const SIZE: (u32, u32) = (1280, 720);
const HELLO: Duration = Duration::from_secs(30);
/// A large map's models and textures are read before `open` is answered.
const OPENED: Duration = Duration::from_secs(300);
const ANSWERED: Duration = Duration::from_secs(30);
const DRAWN: Duration = Duration::from_secs(120);
/// Colours are counted up to this many: a picture of the game has more.
const MOST_COLOURS: usize = 65_536;

/// What a start with `args` prints, and whether no picture was made; `None` when it is not this one.
pub fn run(args: &[std::ffi::OsString]) -> Option<Result<(String, bool), String>> {
    if args.first()?.to_str()? != ARG {
        return None;
    }
    let asked = match asked(&args[1..]) {
        Ok(asked) => asked,
        Err(why) => return Some(Err(why)),
    };
    let tool = match std::env::current_exe() {
        Ok(tool) => tool,
        Err(e) => return Some(Err(format!("the studio's own path: {e}"))),
    };
    let shot = shoot(&tool, &asked, &std::env::temp_dir());
    Some(shot.and_then(|(out, failed)| {
        let text = serde_json::to_string_pretty(&out).map_err(|e| e.to_string())?;
        Ok((text, failed))
    }))
}

/// What a start asks for: the client, its map and the picture's file.
#[derive(Debug, PartialEq)]
pub(super) struct Asked {
    client: PathBuf,
    map: u16,
    out: PathBuf,
}

/// The arguments after the start's name, read; refused in words that say what to give.
pub(super) fn asked(args: &[std::ffi::OsString]) -> Result<Asked, String> {
    let usage = || format!("usage: {USAGE}");
    let number = |text: &str| -> Result<u16, String> {
        text.parse()
            .map_err(|_| format!("{text} is no map number (0 to 65535). {}", usage()))
    };
    let (client, map, out) = match args {
        [file, out] => {
            let file = Path::new(file);
            let (root, name) = client_of(file).ok_or_else(usage)?;
            // The view tool reads map N from `world\<N>.wld` of a client: a map anywhere else has no client to draw.
            let n = (name.to_ascii_lowercase().strip_prefix("world\\"))
                .and_then(|n| n.strip_suffix(".wld").map(str::to_owned))
                .ok_or_else(|| {
                    format!(
                        "{} is not world\\<N>.wld of a client folder: name the client and the map's number. {}",
                        file.display(),
                        usage()
                    )
                })?;
            (root, number(&n)?, out)
        }
        [client, n, out] => (PathBuf::from(client), number(&n.to_string_lossy())?, out),
        _ => return Err(usage()),
    };
    let out = PathBuf::from(out);
    let png = (out.extension()).is_some_and(|e| e.eq_ignore_ascii_case("png"));
    if !png {
        return Err(format!(
            "{} is not a .png: the picture is saved as one",
            out.display()
        ));
    }
    Ok(Asked { client, map, out })
}

/// Where the camera stands and what it looks at, in game coordinates (y up): above and beside the map's first place;
/// with no place, over a field's middle or a dungeon's box.
fn camera(source: &Source, map: u16) -> Result<([f32; 3], [f32; 3], String), String> {
    let name = format!("world\\{map}.wld");
    let at = (source.find(&name)).ok_or_else(|| format!("the client has no {name}"))?;
    let bytes = source.read(at, MOST_MAP_BYTES)?;
    let episode8 = ww::rule_for(&bytes, source.episode8()).map_err(|e| e.to_string())?;
    let world = read_wld(&bytes, episode8).map_err(|e| e.to_string())?;
    let first = (world.placements.iter()).find_map(|l| l.rows.first());
    if let Some(row) = first {
        let p = row.placement.position;
        let eye = [p.x - 45.0, p.y + 40.0, p.z - 45.0];
        return Ok((eye, [p.x, p.y, p.z], "the map's first place".to_owned()));
    }
    if world.field {
        let half = world.extent as f32 / 2.0;
        let eye = [half, half, 0.0];
        return Ok((eye, [half, 0.0, half], "the field's middle".to_owned()));
    }
    // A dungeon's layout begins with its box: two corners of three numbers (`dungeon_write::Doc::parse`).
    let layout = String::from_utf8_lossy(&world.layout).into_owned();
    let dg = (source.find_named(layout.trim_end_matches('\0')))
        .and_then(|at| source.read(at, MOST_MAP_BYTES).ok())
        .filter(|dg| dungeon_write::Doc::parse(dg).is_ok());
    let Some(dg) = dg else {
        return Ok(([0.0, 50.0, -50.0], [0.0; 3], "the map's origin".to_owned()));
    };
    let f = |k: usize| f32::from_le_bytes([dg[k * 4], dg[k * 4 + 1], dg[k * 4 + 2], dg[k * 4 + 3]]);
    let (low, high) = ([f(0), f(1), f(2)], [f(3), f(4), f(5)]);
    let middle = [0, 1, 2].map(|k| (low[k] + high[k]) / 2.0);
    let far = [0, 1, 2]
        .map(|k| (high[k] - low[k]).abs())
        .into_iter()
        .fold(10.0f32, f32::max);
    let eye = [middle[0], middle[1] + far * 0.6, middle[2] - far * 0.6];
    Ok((eye, middle, "the dungeon's box".to_owned()))
}

/// The view tool, started and spoken to.
struct Tool {
    child: Child,
    stdin: Option<ChildStdin>,
    lines: mpsc::Receiver<String>,
    n: u32,
    /// The last frame the tool said it drew.
    frame: Option<Frame>,
}

impl Tool {
    /// `exe --world-view <mode>`, and its first line.
    fn start(exe: &Path, mode: &str) -> Result<(Self, Hello), String> {
        let mut command = Command::new(exe);
        command
            .args([WORLD_VIEW_ARG, mode])
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::inherit());
        crate::process::no_window(&mut command);
        let mut child = command
            .spawn()
            .map_err(|e| format!("{} does not start: {e}", exe.display()))?;
        let (send, lines) = mpsc::channel();
        if let Some(stdout) = child.stdout.take() {
            std::thread::spawn(move || {
                for line in BufReader::new(stdout).lines().map_while(Result::ok) {
                    if send.send(line).is_err() {
                        break;
                    }
                }
            });
        }
        let mut tool = Self {
            stdin: child.stdin.take(),
            child,
            lines,
            n: 0,
            frame: None,
        };
        let until = Instant::now() + HELLO;
        loop {
            match tool.event(until)? {
                Some(Event::Hello(hello)) => return Ok((tool, hello)),
                Some(_) => {}
                None => return Err("the view tool said no hello".to_owned()),
            }
        }
    }

    /// The tool's next line by `until`, when it is an event: a frame is kept. `None` for an answer or another line,
    /// which is given to `answer` when it is one.
    fn line(&mut self, until: Instant) -> Result<(Option<Event>, Option<Answer>), String> {
        let left = until.saturating_duration_since(Instant::now());
        let line = self.lines.recv_timeout(left).map_err(|e| match e {
            mpsc::RecvTimeoutError::Timeout => "the view tool did not answer in time".to_owned(),
            mpsc::RecvTimeoutError::Disconnected => "the view tool ended".to_owned(),
        })?;
        if let Ok(event) = serde_json::from_str::<Event>(&line) {
            if let Event::Frame(frame) = &event {
                self.frame = Some(*frame);
            }
            return Ok((Some(event), None));
        }
        Ok((None, serde_json::from_str::<Answer>(&line).ok()))
    }

    fn event(&mut self, until: Instant) -> Result<Option<Event>, String> {
        Ok(self.line(until)?.0)
    }

    /// Sends `op` and gives its answer; one that is refused is an error in the tool's words.
    fn ask(&mut self, op: Op, limit: Duration) -> Result<(u32, Answer), String> {
        if let Some(why) = op.refusal() {
            return Err(why);
        }
        self.n += 1;
        let n = self.n;
        let line = serde_json::to_string(&Request { n, op }).map_err(|e| e.to_string())?;
        let stdin = self.stdin.as_mut().ok_or("the view tool is closed")?;
        writeln!(stdin, "{line}")
            .and_then(|()| stdin.flush())
            .map_err(|e| format!("the view tool takes no request: {e}"))?;
        let until = Instant::now() + limit;
        loop {
            if let (_, Some(answer)) = self.line(until)? {
                if answer.n != n {
                    continue;
                }
                return match answer.ok {
                    true => Ok((n, answer)),
                    false => Err(answer.error.unwrap_or_else(|| "refused".to_owned())),
                };
            }
        }
    }

    /// Waits for a frame that shows request `n` applied.
    fn drawn(&mut self, n: u32) -> Result<Frame, String> {
        let until = Instant::now() + DRAWN;
        loop {
            if let Some(frame) = self.frame.filter(|f| f.n >= n) {
                return Ok(frame);
            }
            self.line(until)
                .map_err(|why| format!("no frame of the camera was drawn: {why}"))?;
        }
    }
}

impl Drop for Tool {
    fn drop(&mut self) {
        // Its own child: told to end, its stdin closed, and stopped if it stays.
        if let Some(mut stdin) = self.stdin.take() {
            let bye = Request {
                n: self.n + 1,
                op: Op::Bye,
            };
            if let Ok(line) = serde_json::to_string(&bye) {
                let _ = writeln!(stdin, "{line}");
            }
        }
        let until = Instant::now() + Duration::from_secs(5);
        while Instant::now() < until {
            if matches!(self.child.try_wait(), Ok(Some(_))) {
                return;
            }
            std::thread::sleep(Duration::from_millis(50));
        }
        let _ = self.child.kill();
        let _ = self.child.wait();
    }
}

/// The picture `bytes` read again: its size and how many colours it has (counted to [`MOST_COLOURS`]).
pub(super) fn looked_at(bytes: &[u8]) -> Result<(u32, u32, usize), String> {
    let image = read_image(bytes, "png").map_err(|e| format!("the picture does not read: {e}"))?;
    let Stored::Rgba(levels) = &image.stored else {
        return Err("the picture is no plain picture".to_owned());
    };
    let pixels = levels.first().ok_or("the picture has no pixels")?;
    let mut colours = std::collections::HashSet::new();
    for p in pixels.as_chunks::<4>().0 {
        if colours.len() >= MOST_COLOURS {
            break;
        }
        colours.insert(*p);
    }
    Ok((image.width, image.height, colours.len()))
}

/// The picture `bytes` put at `out`, which must not be there: a file of that name is never written over.
pub(super) fn placed(out: &Path, bytes: &[u8]) -> Result<(), String> {
    let mut file = std::fs::OpenOptions::new()
        .write(true)
        .create_new(true)
        .open(out)
        .map_err(|e| match e.kind() {
            std::io::ErrorKind::AlreadyExists => format!(
                "{} is there already: nothing was written. Choose another name",
                out.display()
            ),
            _ => format!("{} cannot be made: {e}", out.display()),
        })?;
    let written = file.write_all(bytes).and_then(|()| file.sync_all());
    drop(file);
    if let Err(e) = written {
        // Its own file, made just now and not whole.
        let _ = std::fs::remove_file(out);
        return Err(format!("{} was not written: {e}", out.display()));
    }
    match std::fs::read(out) {
        Ok(back) if back == bytes => Ok(()),
        _ => {
            // Its own file, made just now and not the picture: it does not stay under the name that was asked for.
            let stays = match std::fs::remove_file(out) {
                Ok(()) => String::new(),
                Err(e) => format!(", and could not be removed ({e})"),
            };
            Err(format!(
                "{} does not read back as it was written{stays}",
                out.display()
            ))
        }
    }
}

/// What the view tool said it left out of the picture (`skipped` of its answer to `open`: counts by kind), as the
/// words the report's check ends with: empty when it left nothing out. An answer that does not say is refused.
pub(super) fn left_out(skipped: Option<&Value>) -> Result<String, String> {
    let counts = skipped
        .and_then(Value::as_object)
        .ok_or("the view tool did not say what of the map it left out of the picture")?;
    let mut said = Vec::new();
    for (kind, n) in counts {
        match n.as_u64() {
            Some(0) => {}
            Some(n) => said.push(format!("{n} {kind}")),
            None => {
                return Err(format!(
                    "the view tool's count of {kind} left out is no number"
                ));
            }
        }
    }
    Ok(match said.is_empty() {
        true => String::new(),
        false => format!(", but the view tool left out of it: {}", said.join(", ")),
    })
}

/// Map `asked.map` drawn by `tool` and saved as `asked.out`, with the scratch folder made in `base`.
fn shoot(tool: &Path, asked: &Asked, base: &Path) -> Result<(Value, bool), String> {
    if asked.out.exists() {
        return Err(format!(
            "{} is there already: nothing was written. Choose another name",
            asked.out.display()
        ));
    }
    // Before anything is drawn: a picture that can be put nowhere is not made.
    let folder = std::path::absolute(&asked.out).ok();
    let folder = folder.as_deref().and_then(Path::parent);
    if !folder.is_some_and(Path::is_dir) {
        return Err(format!(
            "{} is in no folder that is there: nothing was drawn",
            asked.out.display()
        ));
    }
    let source = Source::open(&asked.client)?;
    let (eye, target, at) = camera(&source, asked.map)?;
    // The tool opens the client itself: its index, or the folder.
    let opened = match asked.client.is_dir() {
        true => asked.client.clone(),
        false => crate::legacy::places::sah_of(&asked.client).map_err(|e| e.message)?,
    };
    let opened = std::path::absolute(&opened).unwrap_or(opened);
    drop(source);
    let scratch = Scratch::under(base)?;
    let made = drawn(
        tool,
        &opened,
        asked.map,
        (eye, target),
        &scratch.file("shot.png"),
    );
    let report = made.and_then(|(hello, answer, bytes, card)| {
        let but = left_out(answer.fields.get("skipped"))?;
        let (width, height, colours) = looked_at(&bytes)?;
        if (width, height) != SIZE {
            return Err(format!(
                "the picture is {width} by {height}, not {} by {}",
                SIZE.0, SIZE.1
            ));
        }
        if colours < 2 {
            return Err("the picture is of one colour: nothing of the map was drawn".to_owned());
        }
        placed(&asked.out, &bytes)?;
        Ok(json!({
            "map": asked.map,
            "client": opened.display().to_string(),
            "png": asked.out.display().to_string(),
            "bytes": bytes.len(),
            "width": width,
            "height": height,
            "colours": if colours >= MOST_COLOURS { json!(format!("{MOST_COLOURS} or more")) } else { json!(colours) },
            "camera": { "eye": eye, "target": target, "looks at": at },
            "drawn on": hello.adapter,
            "on the processor": hello.warp,
            // Why the graphics card did not draw it, when the processor did.
            "the graphics card": if card.is_empty() { Value::Null } else { card.join("; ").into() },
            "side": answer.fields.get("side").cloned().unwrap_or(Value::Null),
            "not drawn": answer.fields.get("skipped").cloned().unwrap_or(Value::Null),
            "checks": format!(
                "ok: drawn by the Game picture's renderer in more than one colour, saved, read again, and put under \
                 its name{but}"
            ),
        }))
    });
    let left = scratch.finish().err();
    match report {
        Ok(mut out) => {
            if let Some(left) = left {
                out["note"] = left.into();
            }
            Ok((out, false))
        }
        Err(why) => Ok((
            json!({
                "map": asked.map,
                "client": opened.display().to_string(),
                "checks": format!("failed: {why}"),
                "note": left,
            }),
            true,
        )),
    }
}

/// The map opened and drawn by the view tool, on the graphics card or else on the processor, and the picture it
/// saved at `shot`: the tool's hello, its answer to `open`, and the picture's bytes.
fn drawn(
    tool: &Path,
    client: &Path,
    map: u16,
    (eye, target): ([f32; 3], [f32; 3]),
    shot: &Path,
) -> Result<(Hello, Answer, Vec<u8>, Vec<String>), String> {
    let mut why = Vec::new();
    for mode in ["--hardware", "--warp"] {
        let attempt = || -> Result<(Hello, Answer, Vec<u8>), String> {
            let (mut tool, hello) = Tool::start(tool, mode)?;
            let open = Op::Open(OpenArgs {
                source: client.to_path_buf(),
                keys: Keys::default(),
                map,
                x: target[0],
                z: target[2],
                revision: 1,
                world: None,
                stand_in: None,
            });
            // Nothing is drawn until the camera is set: the tool hands each frame to one of two slots and waits for
            // the studio to give a slot back, which nobody does here, so the frame that is saved is its first.
            tool.ask(Op::Show { on: false }, ANSWERED)?;
            let (_, opened) = tool.ask(open, OPENED)?;
            let (width, height) = SIZE;
            tool.ask(Op::Size { width, height }, ANSWERED)?;
            tool.ask(Op::Camera { eye, target }, ANSWERED)?;
            let (shown, _) = tool.ask(Op::Show { on: true }, ANSWERED)?;
            tool.drawn(shown)?;
            tool.ask(
                Op::Save {
                    path: shot.to_path_buf(),
                },
                ANSWERED,
            )?;
            let bytes = std::fs::read(shot)
                .map_err(|e| format!("the picture the tool saved cannot be read: {e}"))?;
            Ok((hello, opened, bytes))
        };
        match attempt() {
            Ok((hello, opened, bytes)) => return Ok((hello, opened, bytes, why)),
            Err(e) => why.push(format!("{mode}: {e}")),
        }
    }
    Err(why.join("; "))
}

#[cfg(test)]
#[allow(clippy::unwrap_used)]
mod tests {
    use super::*;
    use crate::legacy::map_edit_tests::field;

    fn args(list: &[&str]) -> Vec<std::ffi::OsString> {
        list.iter().map(Into::into).collect()
    }

    #[test]
    fn the_arguments_name_a_client_its_map_and_a_png() {
        let dir = tempfile::tempdir().unwrap();
        let map = dir.path().join("World").join("18.wld");
        let out = dir.path().join("a.png");
        let got = asked(&args(&[map.to_str().unwrap(), out.to_str().unwrap()])).unwrap();
        assert_eq!(
            got,
            Asked {
                client: dir.path().to_path_buf(),
                map: 18,
                out: out.clone()
            }
        );
        let got = asked(&args(&["c:\\x\\data.sah", "7", "b.PNG"])).unwrap();
        assert_eq!((got.client, got.map), (PathBuf::from("c:\\x\\data.sah"), 7));
        // A map that is no world\<N>.wld, a number that is none, another kind of picture, too few or too many.
        let loose = dir.path().join("18.wld");
        let why = asked(&args(&[loose.to_str().unwrap(), "a.png"])).unwrap_err();
        assert!(
            why.contains("is not world\\<N>.wld of a client folder"),
            "{why}"
        );
        let named = dir.path().join("world").join("town.wld");
        let why = asked(&args(&[named.to_str().unwrap(), "a.png"])).unwrap_err();
        assert!(why.contains("town is no map number"), "{why}");
        let why = asked(&args(&["c", "70000", "a.png"])).unwrap_err();
        assert!(why.contains("70000 is no map number"), "{why}");
        let why = asked(&args(&["c", "1", "a.jpg"])).unwrap_err();
        assert!(why.contains("is not a .png"), "{why}");
        assert!(asked(&args(&["c"])).unwrap_err().starts_with("usage: "));
        assert!(
            asked(&args(&["c", "1", "a.png", "x"]))
                .unwrap_err()
                .starts_with("usage: ")
        );
        assert!(run(&args(&["--benchmark", "a"])).is_none());
        assert!(run(&args(&[ARG])).unwrap().is_err());
    }

    #[test]
    fn the_camera_stands_beside_the_first_place_and_a_map_the_client_lacks_is_refused() {
        let dir = tempfile::tempdir().unwrap();
        std::fs::create_dir(dir.path().join("world")).unwrap();
        // The test field's one building stands at (5, 0, 1); both rules read it, so the folder alone does not say
        // which client it is of.
        std::fs::write(dir.path().join("world").join("0.wld"), field(false)).unwrap();
        let source = Source::open(dir.path()).unwrap();
        let why = camera(&source, 0).unwrap_err();
        assert!(why.contains("is not known"), "{why}");
        let why = camera(&source, 3).unwrap_err();
        assert_eq!(why, r"the client has no world\3.wld");
    }

    #[test]
    fn what_the_tool_left_out_of_the_picture_is_said_and_an_answer_that_does_not_say_is_refused() {
        let none = json!({ "models": 0, "textures": 0 });
        assert_eq!(left_out(Some(&none)).unwrap(), "");
        let some = json!({ "models": 3, "textures": 0 });
        assert_eq!(
            left_out(Some(&some)).unwrap(),
            ", but the view tool left out of it: 3 models"
        );
        assert!(left_out(None).unwrap_err().contains("did not say"));
        assert!(
            left_out(Some(&json!(7)))
                .unwrap_err()
                .contains("did not say")
        );
        let odd = json!({ "models": "many" });
        assert!(left_out(Some(&odd)).unwrap_err().contains("is no number"));
    }

    #[test]
    fn a_picture_is_read_again_and_never_put_over_a_file_that_is_there() {
        use studio_formats::texture::codec::encode_png;
        let two = encode_png(2, 1, &[0, 0, 0, 255, 9, 9, 9, 255]).unwrap();
        assert_eq!(looked_at(&two).unwrap(), (2, 1, 2));
        let flat = encode_png(2, 2, &[7; 16]).unwrap();
        assert_eq!(looked_at(&flat).unwrap(), (2, 2, 1));
        assert!(
            looked_at(b"no picture")
                .unwrap_err()
                .starts_with("the picture does not read")
        );
        let dir = tempfile::tempdir().unwrap();
        let out = dir.path().join("a.png");
        placed(&out, &two).unwrap();
        assert_eq!(std::fs::read(&out).unwrap(), two);
        let why = placed(&out, &flat).unwrap_err();
        assert!(
            why.contains("is there already: nothing was written"),
            "{why}"
        );
        assert_eq!(std::fs::read(&out).unwrap(), two);
        let why = placed(&dir.path().join("none").join("a.png"), &two).unwrap_err();
        assert!(why.contains("cannot be made"), "{why}");
        // A start that names a picture that is there makes none, and starts no tool.
        let asked = Asked {
            client: dir.path().to_path_buf(),
            map: 0,
            out,
        };
        let why = shoot(Path::new("no tool"), &asked, dir.path()).unwrap_err();
        assert!(why.contains("is there already"), "{why}");
        // A tool that does not start: said for both ways of drawing, the scratch folder gone, and no picture made.
        std::fs::create_dir(dir.path().join("world")).unwrap();
        let ep8 = crate::legacy::map_edit_tests::field(true);
        std::fs::write(dir.path().join("world").join("0.wld"), ep8).unwrap();
        let asked = Asked {
            out: dir.path().join("b.png"),
            ..asked
        };
        let base = tempfile::tempdir().unwrap();
        let shot = shoot(&dir.path().join("no-tool.exe"), &asked, base.path());
        match shot {
            // Both rules read the small field: the camera cannot be placed, and that is said.
            Err(why) => assert!(why.contains("is not known"), "{why}"),
            Ok((v, failed)) => {
                assert!(failed, "{v:#}");
                let why = v["checks"].as_str().unwrap();
                assert!(
                    why.contains("--hardware: ") && why.contains("--warp: "),
                    "{why}"
                );
            }
        }
        assert!(!asked.out.exists());
        assert_eq!(std::fs::read_dir(base.path()).unwrap().count(), 0);
    }
}
