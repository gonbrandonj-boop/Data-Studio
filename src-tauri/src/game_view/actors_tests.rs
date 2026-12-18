//! The `actors` op, its answer and event, against the fake view tool ([`super::tests::fake_tool`]'s
//! `actors` and `noactors`) and the protocol's own vectors.
#![allow(clippy::unwrap_used, clippy::expect_used)]

use std::path::PathBuf;
use std::sync::{Arc, Mutex};

use serde_json::json;

use super::actors::{ActorsInstalled, NOT_THIS_START, OLD_TOOL};
use super::protocol::{
    Actor, ActorKind, Answer, Event, Hello, Hit, Lighting, Look, MOST_ACTORS, Op, Request, Season,
};
use super::service::Service;
use super::tests::{Recorder, Said, args, fake, tool};
use crate::commands::game_view::pick_answer;
use crate::state::AppState;

/// The tool's longest line.
const LONGEST_LINE: usize = 1 << 20;

/// The fake as the tool, its frames, its `game-view-state` events and its `game-view-actors` events.
struct Fake {
    state: AppState,
    service: Service,
    sink: Recorder,
    said: Said,
    installed: Arc<Mutex<Vec<ActorsInstalled>>>,
}

impl Drop for Fake {
    fn drop(&mut self) {
        self.service.stop();
    }
}

/// The fake `behaviour` started on revision 5.
fn started(behaviour: &'static str) -> Fake {
    let state = AppState::default();
    let (service, said) = fake(behaviour);
    let installed = Arc::new(Mutex::new(Vec::new()));
    let to = installed.clone();
    let service = service.with_actors(Arc::new(move |e| to.lock().unwrap().push(e)));
    let sink = Recorder::default();
    service
        .start(&state, &tool(), args(5), Box::new(sink.clone()))
        .unwrap();
    Fake {
        state,
        service,
        sink,
        said,
        installed,
    }
}

impl Fake {
    fn installed(&self) -> Vec<(u64, u32, u32)> {
        let all = self.installed.lock().unwrap();
        all.iter()
            .map(|e| (e.start, e.done.list, e.done.drawn))
            .collect()
    }

    /// How many `actors` lines the tool has read, as its answer to a camera says: every line before that answer has
    /// been read by the service then.
    fn actors_seen(&self) -> u64 {
        let camera = Op::Camera {
            eye: [0.0, 50.0, -50.0],
            target: [0.0; 3],
        };
        let answer = self.service.request(camera).unwrap();
        answer.fields["actors_seen"].as_u64().unwrap()
    }

    fn show(&self) {
        self.service.request(Op::Show { on: true }).unwrap();
    }
}

fn npc(key: u32) -> Actor {
    Actor {
        key,
        kind: ActorKind::Npc {
            npc_type: 8,
            id: 12,
            x: 100.5,
            y: 20.0,
            z: -30.25,
            heading: 90,
        },
    }
}

fn monster(key: u32) -> Actor {
    Actor {
        key,
        kind: ActorKind::Monster {
            id: 5,
            x: 1.0,
            z: 2.0,
            facing: 45.5,
        },
    }
}

fn until(what: &str, mut done: impl FnMut() -> bool) {
    let end = std::time::Instant::now() + std::time::Duration::from_secs(5);
    while !done() {
        assert!(std::time::Instant::now() < end, "{what}");
        std::thread::sleep(std::time::Duration::from_millis(10));
    }
}

#[test]
fn the_actors_lines_match_the_protocols_vectors() {
    let line = r#"{"n":7,"op":"actors","list":3,"actors":[{"key":1,"kind":"npc","type":8,"id":12,"x":100.5,"y":20,"z":-30.25,"heading":90},{"key":2,"kind":"monster","id":5,"x":1,"z":2,"facing":45.5}]}"#;
    let request: Request = serde_json::from_str(line).unwrap();
    let op = Op::Actors {
        list: 3,
        actors: vec![npc(1), monster(2)],
    };
    assert_eq!(request, Request { n: 7, op });
    assert_eq!(serde_json::to_string(&request).unwrap(), line);
    // A vector of the protocol, written back the same.
    let g1 = r#"{"n":11,"op":"actors","list":7,"actors":[{"key":3,"kind":"npc","type":8,"id":2,"x":10.5,"y":-2,"z":30,"heading":359},{"key":4294967295,"kind":"monster","id":65535,"x":-1,"z":2.25,"facing":-90.5}]}"#;
    let request: Request = serde_json::from_str(g1).unwrap();
    assert_eq!(serde_json::to_string(&request).unwrap(), g1);
    for line in [
        r#"{"n":7,"ok":true,"list":3}"#,
        r#"{"n":7,"ok":false,"error":"actor 1 (key 2): heading must be 0 to 359"}"#,
    ] {
        let answer: Answer = serde_json::from_str(line).unwrap();
        assert_eq!(serde_json::to_string(&answer).unwrap(), line);
    }
    let event = r#"{"actors":{"list":3,"drawn":1,"skipped":1,"why":["this map has no ground the game can stand monsters and guards on"],"looks":[{"id":5,"name":"Wolf","level":3}]}}"#;
    let hello = r#"{"hello":{"version":1,"build":"public","luid":"0x00000000000182e9","adapter":"Fake","warp":true,"world":true,"actors":true}}"#;
    for line in [event, hello] {
        let read: Event = serde_json::from_str(line).unwrap();
        assert_eq!(serde_json::to_string(&read).unwrap(), line);
    }
    // An older tool says nothing of actors.
    let older =
        r#"{"hello":{"version":1,"build":"public","luid":"0x1","adapter":"A","warp":false}}"#;
    let Event::Hello(Hello { actors, .. }) = serde_json::from_str(older).unwrap() else {
        panic!("not a hello");
    };
    assert!(!actors);
    // A hit on an actor names its key and list; a placement's hit is as before.
    let actor = r#"{"list":255,"kind":"npc","row":0,"key":17,"actors":3,"model":"Guard","center":[1.0,2.0,3.0],"radius":1.5}"#;
    let placement =
        r#"{"list":0,"kind":"object","row":4,"model":"tree","center":[1.0,2.0,3.0],"radius":1.5}"#;
    for line in [actor, placement] {
        let hit: Hit = serde_json::from_str(line).unwrap();
        assert_eq!(serde_json::to_string(&hit).unwrap(), line);
    }
    let hit: Hit = serde_json::from_str(actor).unwrap();
    assert_eq!((hit.key, hit.actors), (Some(17), Some(3)));
    assert_eq!(hit.corners, None); // an older tool's: no outline
    // Today's tool sends the box as placed, carried to the page as it came.
    let boxed = r#"{"list":0,"kind":"object","row":4,"model":"tree","center":[1.0,2.0,3.0],"radius":1.5,"corners":[[0.0,0.0,0.0],[1.0,0.0,0.0],[0.0,1.0,0.0],[1.0,1.0,0.0],[0.0,0.0,1.0],[1.0,0.0,1.0],[0.0,1.0,1.0],[1.0,1.0,1.0]]}"#;
    let hit: Hit = serde_json::from_str(boxed).unwrap();
    assert_eq!(hit.corners.map(|c| c[7]), Some([1.0, 1.0, 1.0]));
    assert_eq!(serde_json::to_string(&hit).unwrap(), boxed);
}

/// The longest text the serializer writes for any f32 of a sweep over every bit pattern's high bits, both ends and the
/// whole numbers near 1e15 (written as integers).
fn longest_number() -> f32 {
    let text = |v: f32| serde_json::to_string(&monster_at(v)).unwrap().len();
    let mut sweep: Vec<f32> = (0..=u32::MAX)
        .step_by(4099)
        .map(f32::from_bits)
        .filter(|v| v.is_finite())
        .collect();
    sweep.extend([
        f32::MIN,
        f32::MAX,
        -f32::MIN_POSITIVE,
        -1e-45,
        -999_999_900_000_000.0,
    ]);
    sweep.into_iter().max_by_key(|&v| text(v)).unwrap()
}

fn monster_at(v: f32) -> Actor {
    Actor {
        key: 0,
        kind: ActorKind::Monster {
            id: 0,
            x: v,
            z: v,
            facing: v,
        },
    }
}

#[test]
fn a_full_list_of_the_longest_actors_fits_the_tools_line() {
    let v = longest_number();
    let longest_npc = |key| Actor {
        key,
        kind: ActorKind::Npc {
            npc_type: u8::MAX,
            id: u16::MAX,
            x: v,
            y: v,
            z: v,
            heading: 359,
        },
    };
    let longest_monster = |key| Actor {
        key,
        kind: ActorKind::Monster {
            id: u16::MAX,
            x: v,
            z: v,
            facing: v,
        },
    };
    // An `Actor` holds f32: an f64 copy would print more digits.
    let ActorKind::Npc { x, .. } = longest_npc(0).kind else {
        unreachable!()
    };
    let _: f32 = x;
    for make in [&longest_npc as &dyn Fn(u32) -> Actor, &longest_monster] {
        let actors: Vec<Actor> = (0..MOST_ACTORS as u32)
            .map(|k| make(u32::MAX - k))
            .collect();
        let request = Request {
            n: u32::MAX,
            op: Op::Actors {
                list: u32::MAX,
                actors,
            },
        };
        let line = serde_json::to_string(&request).unwrap();
        assert!(line.len() < 140_000, "{} bytes", line.len());
        assert!(line.len() < LONGEST_LINE);
    }
}

#[test]
fn frames_after_an_actors_answer_are_still_shown() {
    let f = started("actors");
    f.service.actors(5, 1, vec![npc(1), monster(2)]).unwrap();
    until("the frame after the actors answer", || {
        f.sink.seen().contains(&"show 0".to_owned())
    });
    assert!(!f.sink.seen().iter().any(|s| s.starts_with("skip")));
    let ready: Vec<_> = f
        .said
        .all()
        .into_iter()
        .filter_map(|s| s.revision)
        .collect();
    assert!(ready.contains(&5));
}

#[test]
fn a_camera_after_actors_is_answered_before_their_event() {
    let f = started("actors");
    f.service.actors(5, 1, vec![npc(1), monster(2)]).unwrap();
    // The tool still installs: the camera is answered meanwhile.
    assert_eq!(f.actors_seen(), 1);
    assert_eq!(f.installed(), []);
    f.show();
    until("the actors event", || !f.installed().is_empty());
    assert_eq!(f.installed(), [(5, 1, 2)]);
    let done = &f.installed.lock().unwrap()[0];
    let sent = serde_json::to_value(done).unwrap();
    assert_eq!(
        sent["looks"],
        json!([{"id": 5, "name": "Wolf", "level": 3}])
    );
    assert_eq!((&sent["start"], &sent["skipped"]), (&json!(5), &json!(0)));
}

#[test]
fn an_older_tool_is_sent_no_actors_and_says_why() {
    let f = started("noactors");
    let refused = f.service.actors(5, 1, vec![npc(1)]).unwrap_err();
    assert_eq!(refused.message, OLD_TOOL);
    assert_eq!(f.actors_seen(), 0);
    let info = super::GameViewInfo::running(f.service.running().unwrap().0);
    assert!(!info.draws_actors && info.draws_edits);
    let f = started("actors");
    let info = super::GameViewInfo::running(f.service.running().unwrap().0);
    assert!(info.draws_actors);
}

#[test]
fn a_stale_starts_actors_are_dropped() {
    let f = started("actors");
    f.service.actors(5, 1, vec![npc(1)]).unwrap();
    // A new start: list 1 belongs to the start before.
    f.service
        .start(&f.state, &tool(), args(6), Box::new(Recorder::default()))
        .unwrap();
    let late = f.service.actors(5, 2, vec![npc(1)]).unwrap_err();
    assert_eq!(late.message, NOT_THIS_START);
    assert_eq!(f.actors_seen(), 1);
    f.show();
    // The answer after the event: the event was read before it.
    f.actors_seen();
    assert_eq!(f.installed(), []);
    // The new start's own list is passed on.
    f.service.actors(6, 2, vec![npc(1)]).unwrap();
    f.show();
    until("the new start's event", || !f.installed().is_empty());
    assert_eq!(f.installed(), [(6, 2, 1)]);
}

#[test]
fn nothing_is_resent_after_a_reload_or_an_open() {
    let f = started("actors");
    f.service.actors(5, 1, vec![npc(1), monster(2)]).unwrap();
    f.service
        .reload(5, args(7), || Ok(None::<PathBuf>))
        .unwrap();
    assert_eq!(f.actors_seen(), 1);
    // The reload keeps the start: the kept list's event, after its re-install, is passed on.
    f.show();
    until("the kept list's event", || !f.installed().is_empty());
    assert_eq!(f.installed(), [(5, 1, 2)]);
    let mut other = args(8);
    other.map = 4;
    f.service
        .start(&f.state, &tool(), other, Box::new(Recorder::default()))
        .unwrap();
    assert_eq!(f.actors_seen(), 1);
    let look = Look {
        lighting: Lighting::Original,
        minute: None,
        season: Season::None,
        snow: false,
        as_players: true,
    };
    f.service.request(Op::Look(look)).unwrap();
    assert_eq!(f.actors_seen(), 1);
}

#[test]
fn a_refused_list_changes_nothing() {
    let f = started("actors");
    f.service.actors(5, 1, vec![npc(1)]).unwrap();
    f.show();
    until("list 1 installed", || !f.installed().is_empty());
    let before = f.service.actor_lists();
    assert_eq!(before, Some((5, vec![1], Some(1))));

    // The tool's refusal, in its words.
    let refused = f.service.actors(5, 99, vec![npc(7)]).unwrap_err();
    assert_eq!(refused.message, "actor 1: key 7 is already actor 0's");
    assert_eq!(f.service.actor_lists(), before);

    // The studio's own: never sent, in words naming the first bad actor.
    let mut far = npc(3);
    if let ActorKind::Npc { heading, .. } = &mut far.kind {
        *heading = 360;
    }
    let mut lost = monster(4);
    if let ActorKind::Monster { x, .. } = &mut lost.kind {
        *x = f32::NAN;
    }
    let too_many: Vec<Actor> = (0..=MOST_ACTORS as u32).map(npc).collect();
    for (actors, words) in [
        (
            vec![npc(1), npc(2), npc(2)],
            "actor 2: key 2 is already actor 1's",
        ),
        (vec![npc(1), far], "actor 1: heading must be 0 to 359"),
        (vec![lost], "actor 0: x must be a number"),
        (
            too_many,
            "actors holds 1025; the game draws at most 1024 at once",
        ),
    ] {
        let refused = f.service.actors(5, 2, actors.clone()).unwrap_err();
        assert_eq!(refused.message, words);
        // A request sent directly is checked the same.
        let refused = f
            .service
            .request(Op::Actors { list: 2, actors })
            .unwrap_err();
        assert_eq!(refused.message, words);
    }
    assert_eq!(f.actors_seen(), 2);
    assert_eq!(f.service.actor_lists(), before);
}

#[test]
fn a_picks_note_is_read() {
    // Answers: no actor looking straight down, with words; an actor hit; an older tool.
    let down = r#"{"n":9,"ok":true,"hit":null,"note":"Monsters and NPCs cannot be picked looking straight down. Tilt the view to pick them."}"#;
    let actor = r#"{"n":9,"ok":true,"hit":{"list":255,"kind":"monster","row":0,"key":4,"actors":2,"model":"Wolf","center":[1.0,2.0,3.0],"radius":0.5}}"#;
    let older = r#"{"n":9,"ok":true,"hit":null}"#;
    let picked = |line: &str| {
        serde_json::from_str::<Answer>(line)
            .unwrap()
            .picked()
            .unwrap()
    };
    let words =
        "Monsters and NPCs cannot be picked looking straight down. Tilt the view to pick them.";
    assert_eq!(picked(down).note.as_deref(), Some(words));
    assert_eq!(picked(down).hit, None);
    let hit = picked(actor).hit.unwrap();
    assert_eq!((hit.list, hit.key, hit.actors), (255, Some(4), Some(2)));
    assert_eq!(picked(older).note, None);
}

/// `game_view_pick`'s answer as the command makes it. Without `notes` (today's page) the hit alone, exactly
/// as before; with `notes: true` the hit and the note.
#[test]
fn the_pick_command_answers_todays_page_as_before_and_notes_only_when_asked() {
    let placement =
        r#"{"list":0,"kind":"object","row":4,"model":"tree","center":[1.0,2.0,3.0],"radius":1.5}"#;
    let today = format!(r#"{{"n":9,"ok":true,"hit":{placement}}}"#);
    let words =
        "Monsters and NPCs cannot be picked looking straight down. Tilt the view to pick them.";
    let down = format!(r#"{{"n":9,"ok":true,"hit":null,"note":"{words}"}}"#);
    let sent = |line: &str, notes| {
        let picked = serde_json::from_str::<Answer>(line)
            .unwrap()
            .picked()
            .unwrap();
        serde_json::to_string(&pick_answer(picked, notes)).unwrap()
    };
    for notes in [None, Some(false)] {
        assert_eq!(sent(&today, notes), placement, "{notes:?}");
        assert_eq!(sent(&down, notes), "null", "{notes:?}");
    }
    assert_eq!(
        sent(&today, Some(true)),
        format!(r#"{{"hit":{placement}}}"#)
    );
    assert_eq!(
        sent(&down, Some(true)),
        format!(r#"{{"hit":null,"note":"{words}"}}"#)
    );
}
