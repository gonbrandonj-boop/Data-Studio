//! An `.fbx` through the jailed reader child. This test binary is also the child: started with
//! [`fbx_host::HOST_ARG`] it runs [`fbx_host::host_main`], as the studio's exe does. Skips, saying why, when
//! Windows refuses to create the AppContainer profile. Started as `fbx_jailed --exe <program>`, it reads the square
//! through that program as the child instead (the studio's own exe, to see that it answers to the argument).
#![allow(clippy::unwrap_used, clippy::expect_used)]

use std::io::{Cursor, Error, ErrorKind};
use std::time::{Duration, Instant};

use studio_art::model::fbx_host::{self, FbxHost};
use studio_art::model::glb::to_fbx;
use studio_art::model::{fbx, obj};

/// The tests' own profile, removed when they end.
const PROFILE: &str = "DataStudio.Test.FbxHost";

fn png() -> Vec<u8> {
    let picture = image::RgbaImage::from_fn(2, 2, |x, y| {
        image::Rgba([(x * 255) as u8, (y * 255) as u8, 0, 255])
    });
    let mut out = Cursor::new(Vec::new());
    picture.write_to(&mut out, image::ImageFormat::Png).unwrap();
    out.into_inner()
}

/// A painted square as an `.fbx` and the picture it names beside itself, made by the studio's own writers.
fn square() -> Vec<(String, Vec<u8>)> {
    let model = "mtllib m.mtl\nv 0 0 0\nv 1 0 0\nv 1 1 0\nv 0 1 0\nvt 0 0\nvt 1 0\nvt 1 1\nvt 0 1\nusemtl paint\n\
                 f 1/1 2/2 3/3\nf 1/1 3/3 4/4\n";
    let mut open = |name: &str| match name {
        "m.mtl" => Ok(b"newmtl paint\nKd 1 1 1\nmap_Kd paint.png\n".to_vec()),
        "paint.png" => Ok(png()),
        _ => Err(Error::from(ErrorKind::NotFound)),
    };
    let (glb, _) = obj::to_glb(model.as_bytes(), &mut open).unwrap();
    to_fbx::write(&glb, "square").unwrap().files
}

/// What lies beside the `.fbx`, by name; every name asked for is kept.
fn beside<'a>(
    files: &'a [(String, Vec<u8>)],
    asked: &'a mut Vec<String>,
) -> impl FnMut(&str) -> std::io::Result<Vec<u8>> + 'a {
    |name: &str| {
        asked.push(name.to_owned());
        let found = files.iter().skip(1).find(|(n, _)| n == name);
        found
            .map(|(_, bytes)| bytes.clone())
            .ok_or_else(|| Error::from(ErrorKind::NotFound))
    }
}

fn nothing(_: &str) -> std::io::Result<Vec<u8>> {
    Err(Error::from(ErrorKind::NotFound))
}

fn same_as_in_one_process(host: &FbxHost) {
    let files = square();
    assert!(files.len() > 1, "the square's picture is written beside it");
    let (mut asked_here, mut asked_there) = (Vec::new(), Vec::new());
    let here = fbx::to_glb(&files[0].1, &mut beside(&files, &mut asked_here)).unwrap();
    let start = Instant::now();
    let there = fbx_host::to_glb(host, &files[0].1, &mut beside(&files, &mut asked_there)).unwrap();
    println!(
        "    a jailed read of {} bytes took {:?}",
        files[0].1.len(),
        start.elapsed()
    );
    assert_eq!(asked_there, [files[1].0.clone()]);
    assert_eq!(asked_there, asked_here);
    assert_eq!(there.notes, here.notes);
    assert_eq!(there.glb, here.glb);
}

fn a_refused_file_is_said_in_the_same_words(host: &FbxHost) {
    let here = fbx::to_glb(b"no model at all", &mut nothing)
        .err()
        .unwrap()
        .to_string();
    let there = fbx_host::to_glb(host, b"no model at all", &mut nothing)
        .err()
        .unwrap()
        .to_string();
    assert_eq!(there, here);
    // Over the limit: refused here, and no child is started for it (a missing exe would say so).
    let gone = FbxHost::new("Z:\\no\\such\\reader.exe", PROFILE);
    let huge = vec![0u8; fbx::MAX_FBX_BYTES as usize + 1];
    let why = fbx_host::to_glb(&gone, &huge, &mut nothing)
        .err()
        .unwrap()
        .to_string();
    assert!(why.contains("larger than 128 MiB"), "{why}");
}

fn the_memory_cap_ends_the_child(host: &FbxHost) {
    let small = FbxHost {
        memory: Some(48 << 20),
        ..host.clone()
    };
    let file = vec![0u8; 100 << 20];
    let why = fbx_host::to_glb(&small, &file, &mut nothing)
        .err()
        .unwrap()
        .to_string();
    assert!(
        why.contains("more memory than the reader is allowed"),
        "{why}"
    );
    // The same child with room reads a file: the cap is what stopped it.
    let files = square();
    fbx_host::to_glb(&small, &files[0].1, &mut beside(&files, &mut Vec::new())).unwrap();
}

fn the_deadline_ends_the_child(host: &FbxHost) {
    let hurried = FbxHost {
        deadline: Some(Duration::ZERO),
        ..host.clone()
    };
    let files = square();
    let start = Instant::now();
    // The picture is slow to come, so the deadline has passed while the child still waits for it: a child quick
    // enough to answer before a deadline of nothing is no failure of the deadline.
    let mut slow = |name: &str| {
        std::thread::sleep(Duration::from_millis(300));
        nothing(name)
    };
    let why = fbx_host::to_glb(&hurried, &files[0].1, &mut slow)
        .err()
        .unwrap()
        .to_string();
    assert!(why.contains("took longer than 0 seconds"), "{why}");
    assert!(
        start.elapsed() < Duration::from_secs(20),
        "{:?}",
        start.elapsed()
    );
}

fn a_reader_that_cannot_start_reads_nothing(_: &FbxHost) {
    let gone = FbxHost::new("Z:\\no\\such\\reader.exe", PROFILE);
    let files = square();
    let mut asked = Vec::new();
    let why = fbx_host::to_glb(&gone, &files[0].1, &mut beside(&files, &mut asked))
        .err()
        .unwrap()
        .to_string();
    assert!(why.contains("could not start"), "{why}");
    assert!(
        why.contains("never read in the studio's own process"),
        "{why}"
    );
    assert!(asked.is_empty());
}

fn main() {
    if std::env::args().nth(1).as_deref() == Some(fbx_host::HOST_ARG) {
        std::process::exit(fbx_host::host_main());
    }
    let args: Vec<String> = std::env::args().collect();
    if args.get(1).map(String::as_str) == Some("--exe") {
        let host = FbxHost::new(&args[2], PROFILE);
        same_as_in_one_process(&host);
        println!("{} read the square as the jailed child", args[2]);
        let _ = studio_jail::profile::remove(PROFILE);
        return;
    }
    let host = FbxHost::new(std::env::current_exe().unwrap(), PROFILE);
    let files = square();
    if let Err(e) = fbx_host::to_glb(&host, &files[0].1, &mut beside(&files, &mut Vec::new())) {
        println!("SKIPPED: the .fbx reader child does not start here: {e}");
        return;
    }
    type Test = (&'static str, fn(&FbxHost));
    let tests: [Test; 5] = [
        (
            "a jailed read gives what a read in one process gives",
            same_as_in_one_process,
        ),
        (
            "a refused file is said in the same words",
            a_refused_file_is_said_in_the_same_words,
        ),
        (
            "the job's memory cap ends the child",
            the_memory_cap_ends_the_child,
        ),
        (
            "the wall-clock deadline ends the child",
            the_deadline_ends_the_child,
        ),
        (
            "a reader that cannot start reads nothing",
            a_reader_that_cannot_start_reads_nothing,
        ),
    ];
    let mut failed = 0;
    for (name, test) in tests {
        let start = Instant::now();
        match std::panic::catch_unwind(|| test(&host)) {
            Ok(()) => println!("test {name} ... ok ({:?})", start.elapsed()),
            Err(_) => {
                println!("test {name} ... FAILED");
                failed += 1;
            }
        }
    }
    if let Err(e) = studio_jail::profile::remove(PROFILE) {
        println!("the tests' AppContainer profile was not removed: {e}");
    }
    println!("{} passed; {failed} failed", tests.len() - failed);
    if failed > 0 {
        std::process::exit(101);
    }
}
