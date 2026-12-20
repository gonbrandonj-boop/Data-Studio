//! What the view measures of itself as it draws, and the line that tells the studio: `{"counters":{...}}`, written
//! after a frame, at most twice a second. A value that was not measured is left out of the line: never written as 0.

use std::fmt::Write;
use std::time::{Duration, Instant};

/// The line is written no more often than this.
pub const EVERY: Duration = Duration::from_millis(500);
/// After the last frame the line is written again at most this many times, for the graphics card's time of that
/// frame, which is read later.
pub const MOST_LATE: u8 = 4;

/// The view's own measurements. Each is of the last frame drawn, but for `gpu_us` (the last frame whose time the
/// graphics card has given) and `pick_us` (the last pick).
#[derive(Debug, Default, Clone, Copy, PartialEq, Eq)]
pub struct Counters {
    /// The frame these are of: the `seq` of its frame line.
    pub seq: u64,
    /// Microseconds this process spent drawing the frame: choosing what is in view, the Direct3D calls and the copy
    /// into the shared slot.
    pub frame_us: u32,
    /// Microseconds the graphics card spent on a frame, by its own clock (a timestamp query, read a frame or more
    /// later). `None` until one is read, and when the card has no such clock or its clock skipped.
    pub gpu_us: Option<u32>,
    /// Draw calls in the frame: the ground's, the models' and the effects'.
    pub draw_calls: u32,
    /// Placements sent to the graphics card in the frame, and those the map and its monsters and NPCs have.
    pub instances_drawn: u32,
    pub instances: u32,
    /// Triangles sent to the graphics card in the frame (before it clips them).
    pub triangles_drawn: u64,
    /// Textures on the graphics card, and their bytes with every mip level.
    pub textures: u32,
    pub texture_bytes: u64,
    /// Bytes of the vertex, index and placement buffers on the graphics card.
    pub mesh_bytes: u64,
    /// Microseconds the last pick took; `None` before the first.
    pub pick_us: Option<u32>,
}

impl Counters {
    /// The line that carries these, without its `\n`: written into `line` in place of what it held.
    pub fn line_into(&self, line: &mut String) {
        line.clear();
        let _ = write!(
            line,
            r#"{{"counters":{{"seq":{},"frame_us":{}"#,
            self.seq, self.frame_us
        );
        if let Some(gpu) = self.gpu_us {
            let _ = write!(line, r#","gpu_us":{gpu}"#);
        }
        let _ = write!(
            line,
            r#","draw_calls":{},"instances_drawn":{},"instances":{},"triangles_drawn":{},"textures":{},"texture_bytes":{},"mesh_bytes":{}"#,
            self.draw_calls,
            self.instances_drawn,
            self.instances,
            self.triangles_drawn,
            self.textures,
            self.texture_bytes,
            self.mesh_bytes
        );
        if let Some(pick) = self.pick_us {
            let _ = write!(line, r#","pick_us":{pick}"#);
        }
        line.push_str("}}");
    }
}

/// The microseconds since `began`, at most what a `u32` holds (71 minutes).
pub fn micros_since(began: Instant) -> u32 {
    u32::try_from(began.elapsed().as_micros()).unwrap_or(u32::MAX)
}

/// When the counters line is written: after a frame or a pick, but no more often than [`EVERY`]; and again a few
/// times after the last frame while the graphics card's time of it has not been read.
#[derive(Debug, Default)]
pub struct Pace {
    owed: bool,
    late: u8,
    last: Option<Instant>,
}

impl Pace {
    /// A frame was drawn or a pick was made: a line is owed.
    pub fn owe(&mut self) {
        self.owed = true;
        self.late = 0;
    }

    /// How long until a line is to be written: `None` while none is owed.
    pub fn wait(&self, now: Instant) -> Option<Duration> {
        self.owed.then(|| match self.last {
            Some(last) => EVERY.saturating_sub(now.saturating_duration_since(last)),
            None => Duration::ZERO,
        })
    }

    /// Whether a line is to be written now.
    pub fn due(&self, now: Instant) -> bool {
        self.wait(now).is_some_and(|wait| wait.is_zero())
    }

    /// A line was written at `now`; `waiting` when the graphics card's time of the last frame is still to come, so
    /// one more line is owed (at most [`MOST_LATE`] of them).
    pub fn written(&mut self, now: Instant, waiting: bool) {
        self.last = Some(now);
        self.owed = waiting && self.late < MOST_LATE;
        if self.owed {
            self.late += 1;
        }
    }
}

#[cfg(test)]
mod tests {
    #![allow(clippy::unwrap_used)]
    use super::*;

    fn all() -> Counters {
        Counters {
            seq: 7,
            frame_us: 812,
            gpu_us: Some(1934),
            draw_calls: 212,
            instances_drawn: 4166,
            instances: 13_625,
            triangles_drawn: 5_000_000_000,
            textures: 96,
            texture_bytes: 6_000_000_000,
            mesh_bytes: 7_000_000_000,
            pick_us: Some(41),
        }
    }

    #[test]
    fn the_line_names_every_counter_in_its_unit() {
        let mut line = String::from("what it held before");
        all().line_into(&mut line);
        assert_eq!(
            line,
            r#"{"counters":{"seq":7,"frame_us":812,"gpu_us":1934,"draw_calls":212,"instances_drawn":4166,"instances":13625,"triangles_drawn":5000000000,"textures":96,"texture_bytes":6000000000,"mesh_bytes":7000000000,"pick_us":41}}"#
        );
        // It is JSON, one object under one key, every value a whole number.
        let value: serde_json::Value = serde_json::from_str(&line).unwrap();
        let counters = value["counters"].as_object().unwrap();
        assert_eq!(value.as_object().unwrap().len(), 1);
        assert_eq!(counters.len(), 11);
        assert!(counters.values().all(serde_json::Value::is_u64));
        assert_eq!(counters["triangles_drawn"], 5_000_000_000u64);
    }

    #[test]
    fn what_was_not_measured_is_left_out_and_not_written_as_zero() {
        let mut line = String::new();
        let none = Counters {
            gpu_us: None,
            pick_us: None,
            ..all()
        };
        none.line_into(&mut line);
        assert_eq!(
            line,
            r#"{"counters":{"seq":7,"frame_us":812,"draw_calls":212,"instances_drawn":4166,"instances":13625,"triangles_drawn":5000000000,"textures":96,"texture_bytes":6000000000,"mesh_bytes":7000000000}}"#
        );
        let value: serde_json::Value = serde_json::from_str(&line).unwrap();
        let counters = value["counters"].as_object().unwrap();
        assert!(!counters.contains_key("gpu_us") && !counters.contains_key("pick_us"));
        // One without the other, and a measured 0 is written: it is a measurement.
        let zero = Counters {
            gpu_us: Some(0),
            pick_us: None,
            ..all()
        };
        zero.line_into(&mut line);
        let value: serde_json::Value = serde_json::from_str(&line).unwrap();
        assert_eq!(value["counters"]["gpu_us"], 0);
        assert!(value["counters"].get("pick_us").is_none());
        let picked = Counters {
            gpu_us: None,
            pick_us: Some(3),
            ..all()
        };
        picked.line_into(&mut line);
        let value: serde_json::Value = serde_json::from_str(&line).unwrap();
        assert_eq!(value["counters"]["pick_us"], 3);
        assert!(value["counters"].get("gpu_us").is_none());
    }

    #[test]
    fn a_line_is_written_after_a_frame_and_no_more_than_twice_a_second() {
        let start = Instant::now();
        let at = |ms: u64| start + Duration::from_millis(ms);
        let mut pace = Pace::default();
        // Nothing drawn: nothing owed, and the loop need not wake for it.
        assert_eq!(pace.wait(at(0)), None);
        assert!(!pace.due(at(10_000)));
        // The first frame's line is written at once.
        pace.owe();
        assert_eq!(pace.wait(at(0)), Some(Duration::ZERO));
        assert!(pace.due(at(0)));
        pace.written(at(0), false);
        assert_eq!(pace.wait(at(1)), None);
        // Sixty frames in the next second: two lines.
        let mut lines = 0;
        for frame in 1..=60u64 {
            let now = at(frame * 1000 / 60);
            pace.owe();
            if pace.due(now) {
                pace.written(now, false);
                lines += 1;
            }
        }
        assert_eq!(lines, 2);
        // The last frames since are owed a line, when half a second has gone since the last one.
        pace.owe();
        assert_eq!(pace.wait(at(1100)), Some(Duration::from_millis(400)));
        assert!(!pace.due(at(1100)) && pace.due(at(1500)));
    }

    #[test]
    fn a_frame_whose_time_is_still_to_come_is_owed_a_few_more_lines_and_no_more() {
        let start = Instant::now();
        let at = |ms: u64| start + Duration::from_millis(ms);
        let mut pace = Pace::default();
        pace.owe();
        let mut lines = 0;
        for tick in 0..100u64 {
            let now = at(tick * 100);
            if pace.due(now) {
                // The graphics card never answers.
                pace.written(now, true);
                lines += 1;
            }
        }
        assert_eq!(lines, 1 + usize::from(MOST_LATE));
        assert_eq!(pace.wait(at(20_000)), None);
        // One that answers after the first line: one more line, and that is all.
        pace.owe();
        pace.written(at(30_000), true);
        assert!(pace.due(at(30_500)));
        pace.written(at(30_500), false);
        assert_eq!(pace.wait(at(40_000)), None);
    }
}
