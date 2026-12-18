use super::*;
use crate::world::svmap;

/// A map `size` wide whose walls are the cells `walls`.
fn walls_of(size: u32, walls: &[Cell]) -> Vec<u8> {
    let mut bits = vec![0u8; ((size * size) as usize).div_ceil(8)];
    let cells: Vec<u32> = walls
        .iter()
        .map(|&(x, z)| x as u32 + z as u32 * size)
        .collect();
    paint(&mut bits, size, &cells, true).unwrap();
    bits
}

/// A wall across x = 4 from z = 0 to z = 6 on a 10-wide map: open only at z 7 to 9.
fn fence() -> Vec<u8> {
    walls_of(10, &(0..7).map(|z| (4, z)).collect::<Vec<_>>())
}

#[test]
fn sight_stops_at_the_last_open_cell() {
    let bits = fence();
    let grid = Grid::new(10, &bits).unwrap();
    assert_eq!(
        sight(&grid, (1, 2), (8, 2)),
        Sight {
            clear: false,
            last: (3, 2)
        }
    );
    assert!(sight(&grid, (1, 8), (8, 8)).clear);
    // The first cell is not looked at; outside is never clear.
    assert!(sight(&grid, (4, 2), (4, 2)).clear);
    assert!(!sight(&grid, (1, 2), (10, 2)).clear);
}

#[test]
fn sight_steps_along_the_longer_axis_with_the_slope_cut() {
    // From (0, 0) to (2, 4): z is the longer axis, x goes 0.5 a step: cells (0,1) (1,2) (1,3) (2,4).
    let bits = walls_of(8, &[(1, 3)]);
    let grid = Grid::new(8, &bits).unwrap();
    assert_eq!(sight(&grid, (0, 0), (2, 4)).last, (1, 2));
    let open = walls_of(8, &[(2, 3)]);
    assert!(sight(&Grid::new(8, &open).unwrap(), (0, 0), (2, 4)).clear);
}

#[test]
fn a_walk_goes_round_the_wall_and_a_chase_only_near() {
    let bits = fence();
    let grid = Grid::new(10, &bits).unwrap();
    let path = walk(&grid, (1, 2), (8, 2)).unwrap();
    assert_eq!((path[0], path[path.len() - 1]), ((1, 2), (8, 2)));
    assert!(path.iter().all(|&c| grid.open(c)));
    assert!(
        path.windows(2)
            .all(|w| (w[0].0 - w[1].0).abs() <= 1 && (w[0].1 - w[1].1).abs() <= 1)
    );
    // The box of a chase from (1, 2) to (8, 2) reaches z = 2 + 3 = 5 only: no way round.
    assert!(!chases(&grid, (1, 2), (8, 2)));
    assert!(chases(&grid, (1, 8), (8, 8)));
    // From a wall nobody walks.
    assert!(walk(&grid, (4, 2), (8, 2)).is_none());
}

#[test]
fn the_route_box_is_clamped_and_at_most_twenty_wide() {
    let bits = vec![0u8; 100 * 100 / 8];
    let grid = Grid::new(100, &bits).unwrap();
    assert_eq!(route_box(&grid, (2, 2), (6, 2)), ((0, 0), (8, 4)));
    assert_eq!(route_box(&grid, (10, 50), (90, 50)), ((0, 30), (99, 70)));
}

#[test]
fn pockets_are_every_piece_but_the_largest() {
    // A closed ring around (2, 2) on a 10-wide map.
    let ring: Vec<Cell> = [
        (1, 1),
        (2, 1),
        (3, 1),
        (1, 2),
        (3, 2),
        (1, 3),
        (2, 3),
        (3, 3),
    ]
    .into();
    let bits = walls_of(10, &ring);
    let ground = Ground::of(&Grid::new(10, &bits).unwrap());
    assert_eq!(ground.count(), 2);
    let main = ground.main().unwrap();
    assert_eq!(ground.get(main).unwrap().cells, 100 - 9);
    let pockets = ground.pockets(10);
    assert_eq!(
        pockets,
        vec![Pocket {
            cells: 1,
            low: (2, 2),
            high: (2, 2),
            at: (2, 2)
        }]
    );
    assert_ne!(ground.piece((2, 2)), ground.piece((0, 0)));
    assert_eq!(ground.piece((1, 1)), None);
}

#[test]
fn paint_sets_and_clears_and_refuses_cells_off_the_map() {
    let mut bits = vec![0u8; 8];
    assert_eq!(paint(&mut bits, 8, &[0, 9, 9], true).unwrap(), 2);
    assert_eq!(bits[..2], [1, 2]);
    assert_eq!(paint(&mut bits, 8, &[9], false).unwrap(), 1);
    assert!(paint(&mut bits, 8, &[64], true).is_err());
    assert_eq!(bits[..2], [1, 0]);
    assert!(Grid::new(MAX_SIDE + 1, &bits).is_err());
}

/// The client capture the owner keeps (`D:\NotoriousCaptureData`, or `STUDIO_NOTORIOUS_DATA`): every `.svmap` in its
/// data.sah reads, writes back byte for byte, and a painted cell comes back as it was. Skipped without it, unless
/// `STUDIO_REQUIRE_REAL_DATA=1`.
#[test]
fn every_real_server_map_round_trips_through_a_paint() {
    let dir = std::env::var_os("STUDIO_NOTORIOUS_DATA").map_or_else(
        || std::path::PathBuf::from(r"D:\NotoriousCaptureData"),
        Into::into,
    );
    if !dir.join("data.sah").is_file() {
        let required = std::env::var("STUDIO_REQUIRE_REAL_DATA").is_ok_and(|v| v == "1");
        assert!(!required, "{} has no data.sah", dir.display());
        return;
    }
    let index = crate::sah::Sah::read(&dir.join("data.sah")).unwrap();
    let saf = crate::sah::Saf::open(&dir.join("data.saf")).unwrap();
    let mut seen = 0;
    for (path, entry) in index.files() {
        if !path.to_ascii_lowercase().ends_with(b".svmap") {
            continue;
        }
        let name = String::from_utf8_lossy(&path).into_owned();
        let bytes = saf.read(entry.offset, entry.size).unwrap();
        let map = svmap::read(&bytes).unwrap_or_else(|e| panic!("{name}: {e}"));
        assert_eq!(svmap::write(&map), bytes, "{name} writes back as it was");
        let mut painted = map.clone();
        let cells = [0, map.size * map.size / 2, map.size * map.size - 1];
        let was: Vec<bool> = cells
            .iter()
            .map(|&c| map.walls[c as usize / 8] >> (c % 8) & 1 == 1)
            .collect();
        paint(&mut painted.walls, map.size, &cells, true).unwrap();
        let again = svmap::read(&svmap::write(&painted)).unwrap();
        assert_eq!(again, painted, "{name} keeps its painted walls");
        for (&cell, &wall) in cells.iter().zip(&was) {
            paint(&mut painted.walls, map.size, &[cell], wall).unwrap();
        }
        assert_eq!(svmap::write(&painted), bytes, "{name} is back as it was");
        if map.size <= MAX_SIDE {
            Ground::of(&Grid::new(map.size, &map.walls).unwrap());
        }
        seen += 1;
    }
    assert!(seen > 0, "{} holds no server map", dir.display());
}
