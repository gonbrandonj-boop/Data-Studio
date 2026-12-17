//! The compositor against a real producer on WARP, in a hidden window the test makes. The producer (the view tool's
//! side: two shared slots, keyed mutex) is this test binary run again with `STUDIO_VIEW_TEST_ROLE=producer` in the
//! child's environment; every child is killed and waited for when its test ends (W7 plan, Task S1).
#![cfg(windows)]
#![allow(clippy::unwrap_used, clippy::expect_used)]

use std::io::{BufRead, BufReader, Lines, Read, Write};
use std::os::windows::io::AsRawHandle;
use std::process::{Child, ChildStdout, Command, Stdio};
use std::time::{Duration, Instant};

use studio_view::{Compositor, Producer, Rect, TestWindow, ViewError, warp_luid};

const ROLE: &str = "STUDIO_VIEW_TEST_ROLE";
const WIDTH: u32 = 64;
const HEIGHT: u32 = 48;
const GREEN: [u8; 4] = [10, 200, 30, 255];
const BLUE: [u8; 4] = [20, 40, 220, 255];
const RED: [u8; 4] = [230, 10, 10, 255];

/// True in the child a test started as its tool.
fn producing() -> bool {
    std::env::var(ROLE).is_ok_and(|role| role == "producer")
}

/// What the child does once both slots are drawn (slot 0 green, slot 1 blue).
enum Then {
    Wait,
    /// Takes slot 0's key 1 and keeps it, as a tool that hangs in the middle of a frame.
    Hold,
    /// On a line from its parent, draws slot 0 red (key 0 within 5 s) and prints `again ok` or `again <error>`.
    DrawAgain,
}

/// The child's side: both slots on WARP, drawn; prints `handles <slot 0> <slot 1> <pid>`, does `then`, and waits until
/// its stdin closes.
fn produce(then: Then) {
    let mut producer = Producer::new(WIDTH, HEIGHT).unwrap();
    producer.draw(0, GREEN).unwrap();
    producer.draw(1, BLUE).unwrap();
    if let Then::Hold = then {
        producer.hold(0).unwrap();
    }
    let [slot0, slot1] = producer.handles();
    println!("handles {slot0} {slot1} {}", std::process::id());
    let mut stdin = std::io::stdin().lock();
    if let Then::DrawAgain = then {
        stdin.read_line(&mut String::new()).unwrap();
        match producer.draw(0, RED) {
            Ok(()) => println!("again ok"),
            Err(e) => println!("again {e}"),
        }
    }
    let _ = stdin.read_to_end(&mut Vec::new());
}

/// The parent's side of one producer: the test `test` of this binary run again as the tool; killed and waited for
/// when dropped, so it never outlives its test.
struct Tool {
    child: Child,
    handles: [u64; 2],
    lines: Lines<BufReader<ChildStdout>>,
}

impl Tool {
    fn start(test: &str) -> Tool {
        let mut child = Command::new(std::env::current_exe().unwrap())
            .args([test, "--exact", "--nocapture"])
            .env(ROLE, "producer")
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .spawn()
            .unwrap();
        let mut tool = Tool {
            lines: BufReader::new(child.stdout.take().unwrap()).lines(),
            child,
            handles: [0, 0],
        };
        let line = tool.line("handles ");
        let words: Vec<u64> = line
            .split(' ')
            .skip(1)
            .map(|word| word.parse().unwrap())
            .collect();
        assert_eq!(words.len(), 3, "{line}");
        assert_eq!(words[2], u64::from(tool.child.id()), "the producer's PID");
        tool.handles = [words[0], words[1]];
        tool
    }

    /// The producer's next line that starts with `start`.
    fn line(&mut self, start: &str) -> String {
        (&mut self.lines)
            .map_while(Result::ok)
            .find(|line| line.starts_with(start))
            .unwrap_or_else(|| panic!("the producer printed no {start:?} line"))
    }

    /// Asks a `Then::DrawAgain` producer to draw slot 0 again; its answer.
    fn draw_again(&mut self) -> String {
        let stdin = self.child.stdin.as_mut().unwrap();
        stdin.write_all(b"again\n").unwrap();
        stdin.flush().unwrap();
        self.line("again ")
    }

    /// The tool's process handle, as the studio holds it.
    fn process(&self) -> isize {
        self.child.as_raw_handle() as isize
    }
}

impl Drop for Tool {
    fn drop(&mut self) {
        let _ = self.child.kill();
        let _ = self.child.wait();
    }
}

fn compositor(window: &TestWindow) -> Compositor {
    Compositor::new(window.hwnd(), warp_luid().unwrap()).unwrap()
}

#[test]
fn shows_the_tools_frame() {
    if producing() {
        return produce(Then::Wait);
    }
    let tool = Tool::start("shows_the_tools_frame");
    let window = TestWindow::new().unwrap();
    let mut view = compositor(&window);
    view.open_frames(tool.process(), tool.handles, WIDTH, HEIGHT)
        .unwrap();
    view.show(0).unwrap();
    let pixels = view.read_back();
    assert_eq!(pixels.len(), (WIDTH * HEIGHT * 4) as usize);
    let centre = ((HEIGHT / 2 * WIDTH + WIDTH / 2) * 4) as usize;
    assert_eq!(pixels[centre..centre + 4], GREEN);
}

#[test]
fn a_held_slot_is_busy_not_a_hang() {
    if producing() {
        return produce(Then::Hold);
    }
    let tool = Tool::start("a_held_slot_is_busy_not_a_hang");
    let window = TestWindow::new().unwrap();
    let mut view = compositor(&window);
    view.open_frames(tool.process(), tool.handles, WIDTH, HEIGHT)
        .unwrap();
    let started = Instant::now();
    assert_eq!(view.show(0), Err(ViewError::Busy));
    assert!(
        started.elapsed() < Duration::from_millis(500),
        "{:?}",
        started.elapsed()
    );
}

#[test]
fn bad_slot_is_refused() {
    let window = TestWindow::new().unwrap();
    let mut view = compositor(&window);
    assert_eq!(view.show(2), Err(ViewError::BadSlot));
}

#[test]
fn place_moves_without_new_frames() {
    let window = TestWindow::new().unwrap();
    let mut view = compositor(&window);
    let rect = Rect {
        x: 10,
        y: 20,
        width: 300,
        height: 200,
    };
    view.place(rect).unwrap();
    view.place(Rect {
        x: -4,
        y: 41,
        ..rect
    })
    .unwrap();
}

/// The picture at the centre of the last frame shown.
fn centre(view: &Compositor) -> [u8; 4] {
    let pixels = view.read_back();
    let at = ((HEIGHT / 2 * WIDTH + WIDTH / 2) * 4) as usize;
    pixels[at..at + 4].try_into().unwrap()
}

#[test]
fn skip_returns_the_slot_without_showing() {
    if producing() {
        return produce(Then::DrawAgain);
    }
    let mut tool = Tool::start("skip_returns_the_slot_without_showing");
    let window = TestWindow::new().unwrap();
    let mut view = compositor(&window);
    view.open_frames(tool.process(), tool.handles, WIDTH, HEIGHT)
        .unwrap();
    view.show(1).unwrap();
    assert_eq!(centre(&view), BLUE);
    view.skip(0).unwrap();
    assert_eq!(centre(&view), BLUE, "the skipped frame is not shown");
    assert_eq!(tool.draw_again(), "again ok", "the tool has slot 0 back");
    view.show(0).unwrap();
    assert_eq!(centre(&view), RED);
}

#[test]
fn skip_bad_slot_is_refused() {
    let window = TestWindow::new().unwrap();
    let mut view = compositor(&window);
    assert_eq!(view.skip(2), Err(ViewError::BadSlot));
    assert_eq!(view.skip(0), Err(ViewError::NotOpen));
}

#[test]
fn skip_held_slot_is_busy() {
    if producing() {
        return produce(Then::Hold);
    }
    let tool = Tool::start("skip_held_slot_is_busy");
    let window = TestWindow::new().unwrap();
    let mut view = compositor(&window);
    view.open_frames(tool.process(), tool.handles, WIDTH, HEIGHT)
        .unwrap();
    let started = Instant::now();
    assert_eq!(view.skip(0), Err(ViewError::Busy));
    assert!(
        started.elapsed() < Duration::from_millis(500),
        "{:?}",
        started.elapsed()
    );
}
