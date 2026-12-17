//! Where the studio's window was, how large, and whether it was maximized: kept in the preferences when the studio ends
//! and put back before the window is shown.

use std::sync::{Mutex, PoisonError};

use serde::{Deserialize, Serialize};
use tauri::{AppHandle, Manager, PhysicalPosition, PhysicalRect, PhysicalSize, WebviewWindow};

use crate::prefs;

/// In physical pixels: the outer corner and the inner size, as Tauri sets them. The corner and size are those of the
/// window while it is not maximized.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Place {
    pub x: i32,
    pub y: i32,
    pub width: u32,
    pub height: u32,
    #[serde(default)]
    pub maximized: bool,
}

type Screen = PhysicalRect<i32, u32>;

/// The strip at the window's top it is dragged by, and how much of it must be on a screen to be found and dragged.
const TITLE_BAR: i64 = 40;
const SEEN_WIDTH: i64 = 120;
const SEEN_HEIGHT: i64 = 20;
/// The least size of the window, before the screen's scale: `minWidth` and `minHeight` of `tauri.conf.json`.
const LEAST: (f64, f64) = (1100.0, 680.0);

/// A screen's work area and its scale.
type Room = (Screen, f64);

impl Place {
    /// How much of the title bar's width is on `screen`, when that is enough to find it and drag it.
    fn title_bar_on(&self, screen: &Screen) -> Option<i64> {
        let shared = |from: i32, len: i64, start: i32, size: u32| {
            let (from, start) = (i64::from(from), i64::from(start));
            (from + len).min(start + i64::from(size)) - from.max(start)
        };
        let (at, size) = (screen.position, screen.size);
        let width = shared(self.x, self.width.into(), at.x, size.width);
        (width >= SEEN_WIDTH && shared(self.y, TITLE_BAR, at.y, size.height) >= SEEN_HEIGHT)
            .then_some(width)
    }

    /// This place with a size between the window's least and what `room` has space for; where it has less, that.
    fn sized_for(&self, (screen, scale): &Room) -> Self {
        let fit =
            |size: u32, room: u32, least: f64| size.clamp(room.min((least * scale) as u32), room);
        Place {
            width: fit(self.width, screen.size.width, LEAST.0),
            height: fit(self.height, screen.size.height, LEAST.1),
            ..*self
        }
    }

    /// Where the window opens: the place on the screen that shows most of its title bar, sized for that screen, and
    /// whether the corner holds. It does not when no screen shows the title bar: the size is then the main screen's.
    /// `None` without any screen.
    fn opens(&self, rooms: &[Room], main: Option<&Room>) -> Option<(Self, bool)> {
        rooms
            .iter()
            .map(|room| (self.sized_for(room), &room.0))
            .filter_map(|(place, screen)| Some((place.title_bar_on(screen)?, place)))
            .max_by_key(|(seen, _)| *seen)
            .map(|(_, place)| (place, true))
            .or_else(|| Some((self.sized_for(main.or(rooms.first())?), false)))
    }
}

/// The window's place as it changes.
struct Follow {
    place: Place,
    /// The corner before the last move: Windows reports the move of a window being maximized before it says that it
    /// is maximized.
    before: (i32, i32),
}

impl Follow {
    fn new(place: Place) -> Self {
        Follow {
            place,
            before: (place.x, place.y),
        }
    }

    fn moved(&mut self, to: PhysicalPosition<i32>, maximized: bool) {
        if !maximized {
            self.before = (self.place.x, self.place.y);
            (self.place.x, self.place.y) = (to.x, to.y);
        }
    }

    /// `at`: the window's corner now.
    fn resized(&mut self, to: PhysicalSize<u32>, at: PhysicalPosition<i32>, maximized: bool) {
        if !maximized {
            self.place = Place {
                x: at.x,
                y: at.y,
                width: to.width,
                height: to.height,
                maximized,
            };
            self.before = (at.x, at.y);
        } else if !self.place.maximized {
            (self.place.x, self.place.y) = self.before;
            self.place.maximized = true;
        }
    }
}

/// What [`restore`] found kept, and the place now.
pub struct Window {
    kept: Option<Place>,
    follow: Mutex<Follow>,
}

/// Puts the hidden window where it was and shows it. On a screen that is gone it keeps its size, as far as the main
/// screen has room, and opens in the middle. Whatever fails, the window is shown.
pub fn restore(window: &WebviewWindow) {
    let kept = prefs::config_dir()
        .and_then(|dir| prefs::load(&dir))
        .unwrap_or_else(|e| {
            tracing::warn!("the window opens in its usual place: {}", e.message);
            prefs::Prefs::default()
        })
        .window;
    if let Some(kept) = &kept {
        logged(put_back(window, kept));
    }
    logged(follow_from(window, kept));
    if kept.is_some_and(|k| k.maximized) {
        logged(window.maximize());
    }
    logged(window.show());
}

fn logged(step: tauri::Result<()>) {
    if let Err(e) = step {
        tracing::warn!("the window's place or size at the start: {e}");
    }
}

fn put_back(window: &WebviewWindow, kept: &Place) -> tauri::Result<()> {
    let room = |m: &tauri::Monitor| (*m.work_area(), m.scale_factor());
    let rooms: Vec<Room> = window.available_monitors()?.iter().map(room).collect();
    let main = window.primary_monitor()?.as_ref().map(room);
    let Some((place, corner_holds)) = kept.opens(&rooms, main.as_ref()) else {
        return Ok(());
    };
    let size = PhysicalSize::new(place.width, place.height);
    if corner_holds {
        // The corner first: a screen with another scale changes the size of a window that comes to it.
        window.set_position(PhysicalPosition::new(place.x, place.y))?;
        window.set_size(size)
    } else {
        window.set_size(size)?;
        window.center()
    }
}

/// Starts noting the window's place, from where it is now.
fn follow_from(window: &WebviewWindow, kept: Option<Place>) -> tauri::Result<()> {
    let (at, size) = (window.outer_position()?, window.inner_size()?);
    window.app_handle().manage(Window {
        kept,
        follow: Mutex::new(Follow::new(Place {
            x: at.x,
            y: at.y,
            width: size.width,
            height: size.height,
            maximized: kept.is_some_and(|k| k.maximized),
        })),
    });
    Ok(())
}

/// Notes a move or a new size of the window; a minimized one keeps the place it had.
pub fn follow(app: &AppHandle, event: &tauri::WindowEvent) {
    let (Some(window), Some(state)) = (app.get_webview_window("main"), app.try_state::<Window>())
    else {
        return;
    };
    if window.is_minimized().unwrap_or(true) {
        return;
    }
    let maximized = window.is_maximized().unwrap_or(false);
    let mut follow = state.follow.lock().unwrap_or_else(PoisonError::into_inner);
    match event {
        tauri::WindowEvent::Moved(to) => follow.moved(*to, maximized),
        tauri::WindowEvent::Resized(to) => {
            if let Ok(at) = window.outer_position() {
                follow.resized(*to, at, maximized);
            }
        }
        _ => {}
    }
}

/// Keeps the window's place for the next start, when it changed.
pub fn keep(app: &AppHandle) {
    let Some(state) = app.try_state::<Window>() else {
        return;
    };
    let place = state
        .follow
        .lock()
        .unwrap_or_else(PoisonError::into_inner)
        .place;
    if state.kept == Some(place) {
        return;
    }
    if let Err(e) = prefs::config_dir()
        .and_then(|dir| prefs::update(&dir, |p| p.window = Some(place)).map(|_| ()))
    {
        tracing::warn!("the window's place was not kept: {}", e.message);
    }
}

#[cfg(test)]
#[allow(clippy::unwrap_used)]
mod tests {
    use super::*;

    const PLACE: Place = Place {
        x: 100,
        y: 50,
        width: 1480,
        height: 920,
        maximized: false,
    };

    fn screen(x: i32, y: i32, width: u32, height: u32) -> Screen {
        Screen {
            position: PhysicalPosition::new(x, y),
            size: PhysicalSize::new(width, height),
        }
    }

    #[test]
    fn a_place_counts_only_where_its_title_bar_can_be_reached() {
        let main = screen(0, 0, 1920, 1040);
        let on = |x, y| Place { x, y, ..PLACE }.title_bar_on(&main).is_some();
        assert!(on(100, 50) && on(-8, -8) && on(-1360, 0) && on(1800, 1020));
        assert!(!on(-1361, 0) && !on(1801, 0), "too little of its width");
        assert!(!on(0, 1021) && !on(0, -21), "its top is off the screen");
        // It was on a second screen to the left, which is gone.
        let left = Place { x: -1900, ..PLACE };
        assert!(left.title_bar_on(&screen(-1920, 0, 1920, 1040)).is_some());
        assert!(left.title_bar_on(&main).is_none());
        let far = Place {
            x: i32::MAX,
            width: u32::MAX,
            ..PLACE
        };
        assert!(far.title_bar_on(&main).is_none());
    }

    #[test]
    fn the_size_fits_the_screen_the_window_opens_on() {
        let main = (screen(0, 0, 1920, 1040), 1.0);
        let left = (screen(-2560, 0, 2560, 1400), 1.0);
        let opens = |place: Place, rooms: &[Room]| place.opens(rooms, rooms.first());
        let huge = Place {
            width: u32::MAX,
            height: u32::MAX,
            ..PLACE
        };
        let full = Place {
            width: 1920,
            height: 1040,
            ..PLACE
        };
        assert_eq!(opens(huge, &[main]), Some((full, true)));
        // Too wide and far to the left: what is left of it after the cut is on no screen.
        let gone = Place {
            x: i32::MIN,
            y: i32::MIN,
            ..huge
        };
        let (place, corner_holds) = opens(gone, &[main]).unwrap();
        assert_eq!(
            (place.width, place.height, corner_holds),
            (1920, 1040, false)
        );
        let tiny = Place {
            width: 0,
            height: 1,
            ..PLACE
        };
        let least = Place {
            width: 1100,
            height: 680,
            ..PLACE
        };
        assert_eq!(opens(tiny, &[main]), Some((least, true)));
        // The least size grows with the screen's scale, but never past a screen smaller than it.
        let scaled = (screen(0, 0, 3840, 2080), 1.5);
        assert_eq!(opens(tiny, &[scaled]).unwrap().0.width, 1650);
        let small = (screen(0, 0, 992, 1802), 1.0);
        let (place, _) = opens(PLACE, &[small]).unwrap();
        assert_eq!((place.width, place.height), (992, 920));
        // Over two screens: the one with more of it.
        let wide = Place {
            x: -2100,
            width: 2500,
            ..PLACE
        };
        assert_eq!(opens(wide, &[main, left]), Some((wide, true)));
        assert_eq!(opens(PLACE, &[]), None);
    }

    #[test]
    fn a_maximized_window_keeps_the_place_it_had_before() {
        let mut f = Follow::new(PLACE);
        f.moved(PhysicalPosition::new(300, 200), false);
        // Maximizing: the move comes first, while the window still says it is not maximized.
        f.moved(PhysicalPosition::new(0, 0), false);
        let full = PhysicalSize::new(1920, 1040);
        f.resized(full, PhysicalPosition::new(0, 0), true);
        f.resized(full, PhysicalPosition::new(0, 0), true);
        let was = Place {
            x: 300,
            y: 200,
            ..PLACE
        };
        assert_eq!(
            f.place,
            Place {
                maximized: true,
                ..was
            }
        );
        // And back.
        f.moved(PhysicalPosition::new(300, 200), true);
        f.resized(
            PhysicalSize::new(1480, 920),
            PhysicalPosition::new(300, 200),
            false,
        );
        assert_eq!(f.place, was);
    }
}
