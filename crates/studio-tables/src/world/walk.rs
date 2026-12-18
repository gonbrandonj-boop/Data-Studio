//! Where one can stand, see and walk on a server map's walk bitmap, by the old server's documented rules: a cell
//! (x, z) is bit `x + z * size`, lowest bit first, set = a wall; coordinates truncate; outside the map is no ground.
//!
//! - **Sight** (`LineClear`): the cells along the line from one cell to the other, stepped along the longer axis with
//!   the other by the slope, truncated, none a wall; the first cell is not looked at. On a wall the answer is the
//!   last open cell before it.
//! - **Chase**: sight, else a route of the eight neighbours inside the box of the two cells widened by the smaller of
//!   half their distance and 20, clamped to the map (`Route`).
//! - **Walk**: a route of the eight neighbours over the whole map.
//!
//! The server knows no heights, so a bridge reads as open or as a wall. Only maps up to [`MAX_SIDE`] are walked: every
//! map of the game is 2048 or less.

use std::collections::VecDeque;

use crate::error::{FormatError, Result};

/// The widest map routes and pockets are worked out for: 16 million cells.
pub const MAX_SIDE: u32 = 4096;
/// `Route` looks this far around the two cells at most.
const ROUTE_REACH: i64 = 20;
/// The eight neighbours of a cell.
const STEPS: [(i32, i32); 8] = [
    (-1, -1),
    (0, -1),
    (1, -1),
    (1, 0),
    (1, 1),
    (0, 1),
    (-1, 1),
    (-1, 0),
];

/// A cell of the map.
pub type Cell = (i32, i32);

/// A map's walls, read as the server reads them.
#[derive(Clone, Copy)]
pub struct Grid<'a> {
    size: i32,
    walls: &'a [u8],
}

impl<'a> Grid<'a> {
    /// Refused above [`MAX_SIDE`], so a route or a pocket never takes more than some hundred MB.
    pub fn new(size: u32, walls: &'a [u8]) -> Result<Self> {
        if size == 0 || size > MAX_SIDE {
            return Err(FormatError::invalid(format!(
                "walls: a map {size} wide is not walked (1 to {MAX_SIDE})"
            )));
        }
        Ok(Self {
            size: size as i32,
            walls,
        })
    }

    pub fn size(&self) -> i32 {
        self.size
    }

    pub fn inside(&self, (x, z): Cell) -> bool {
        (0..self.size).contains(&x) && (0..self.size).contains(&z)
    }

    fn index(&self, (x, z): Cell) -> usize {
        x as usize + z as usize * self.size as usize
    }

    /// A short bitmap (only a hand-made map has one) reads as open, as the server reads it.
    fn wall(&self, cell: Cell) -> bool {
        let bit = self.index(cell);
        self.walls
            .get(bit / 8)
            .is_some_and(|b| (b >> (bit % 8)) & 1 == 1)
    }

    /// Inside the map and no wall.
    pub fn open(&self, cell: Cell) -> bool {
        self.inside(cell) && !self.wall(cell)
    }
}

/// What a look from one cell to another finds.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Sight {
    pub clear: bool,
    /// The last open cell along the line: the far cell when it is clear.
    pub last: Cell,
}

/// `LineClear` from `from` to `to`. A cell outside the map is never clear, and its line is not looked at.
pub fn sight(grid: &Grid, from: Cell, to: Cell) -> Sight {
    let blocked = Sight {
        clear: false,
        last: from,
    };
    if !grid.inside(from) || !grid.inside(to) {
        return blocked;
    }
    let (dx, dz) = (to.0 - from.0, to.1 - from.1);
    let (along_x, long, short) = match dx.abs() > dz.abs() {
        true => (true, dx, dz),
        false => (false, dz, dx),
    };
    let (step, slope) = (
        long.signum(),
        f64::from(short.abs()) / f64::from(long.abs().max(1)),
    );
    let slope = slope * f64::from(short.signum());
    let start = if along_x { from } else { (from.1, from.0) };
    let mut last = from;
    // Added up step by step, as the server does, so a line truncates where its does.
    let mut other = f64::from(start.1);
    for i in 1..=long.abs() {
        let main = start.0 + step * i;
        other += slope;
        let cell = if along_x {
            (main, other as i32)
        } else {
            (other as i32, main)
        };
        if grid.wall(cell) {
            return Sight { clear: false, last };
        }
        last = cell;
    }
    Sight {
        clear: true,
        last: to,
    }
}

/// The box `Route` looks in: both cells widened by the smaller of half their distance and 20, clamped to the map.
pub fn route_box(grid: &Grid, from: Cell, to: Cell) -> (Cell, Cell) {
    let far = (i64::from(to.0 - from.0).pow(2) + i64::from(to.1 - from.1).pow(2)) as f64;
    let margin = ((far.sqrt() / 2.0) as i64).min(ROUTE_REACH) as i32;
    let clamp = |v: i32| v.clamp(0, grid.size - 1);
    let low = (
        clamp(from.0.min(to.0) - margin),
        clamp(from.1.min(to.1) - margin),
    );
    let high = (
        clamp(from.0.max(to.0) + margin),
        clamp(from.1.max(to.1) + margin),
    );
    (low, high)
}

/// The fewest steps from `from` to `to` over open cells inside `within` (the whole map when `None`), both ends
/// included; the first cell is not looked at, as the server starts a route from where one stands. `None` when there
/// is no way, or an end lies outside.
pub fn route(grid: &Grid, from: Cell, to: Cell, within: Option<(Cell, Cell)>) -> Option<Vec<Cell>> {
    let (low, high) = within.unwrap_or(((0, 0), (grid.size - 1, grid.size - 1)));
    let inside = |(x, z): Cell| x >= low.0 && x <= high.0 && z >= low.1 && z <= high.1;
    if !grid.inside(from) || !grid.inside(to) || !inside(from) || !inside(to) {
        return None;
    }
    if from == to {
        return Some(vec![from]);
    }
    // The cell each was reached from, plus 1; 0 is not reached.
    let mut came = vec![0u32; (grid.size as usize).pow(2)];
    came[grid.index(from)] = grid.index(from) as u32 + 1;
    let mut queue = VecDeque::from([from]);
    while let Some(cell) = queue.pop_front() {
        for (sx, sz) in STEPS {
            let next = (cell.0 + sx, cell.1 + sz);
            if !inside(next) || !grid.open(next) || came[grid.index(next)] != 0 {
                continue;
            }
            came[grid.index(next)] = grid.index(cell) as u32 + 1;
            if next == to {
                return Some(back(grid, &came, from, to));
            }
            queue.push_back(next);
        }
    }
    None
}

fn back(grid: &Grid, came: &[u32], from: Cell, to: Cell) -> Vec<Cell> {
    let size = grid.size as usize;
    let mut path = vec![to];
    let mut at = grid.index(to);
    while at != grid.index(from) {
        at = came[at] as usize - 1;
        path.push(((at % size) as i32, (at / size) as i32));
    }
    path.reverse();
    path
}

/// Whether a monster at `from` comes after one at `to`: it sees it, else `Route` finds a way in its box.
pub fn chases(grid: &Grid, from: Cell, to: Cell) -> bool {
    sight(grid, from, to).clear || route(grid, from, to, Some(route_box(grid, from, to))).is_some()
}

/// A walk from `from` to `to` over the whole map; `None` when `from` is a wall or nothing joins them.
pub fn walk(grid: &Grid, from: Cell, to: Cell) -> Option<Vec<Cell>> {
    match grid.open(from) {
        true => route(grid, from, to, None),
        false => None,
    }
}

/// One piece of open ground that the rest of the map does not join.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Pocket {
    pub cells: u32,
    /// The box around it.
    pub low: Cell,
    pub high: Cell,
    /// Its first cell, row by row.
    pub at: Cell,
}

/// The pieces of open ground of a map, each cell with its piece (eight neighbours join).
pub struct Ground {
    size: i32,
    /// Each cell's piece plus 1; 0 for a wall.
    piece: Vec<u32>,
    pockets: Vec<Pocket>,
}

impl Ground {
    pub fn of(grid: &Grid) -> Self {
        let size = grid.size;
        let mut piece = vec![0u32; (size as usize).pow(2)];
        let mut pockets: Vec<Pocket> = Vec::new();
        let mut stack = Vec::new();
        for z in 0..size {
            for x in 0..size {
                if piece[grid.index((x, z))] != 0 || !grid.open((x, z)) {
                    continue;
                }
                let id = pockets.len() as u32 + 1;
                let mut found = Pocket {
                    cells: 0,
                    low: (x, z),
                    high: (x, z),
                    at: (x, z),
                };
                piece[grid.index((x, z))] = id;
                stack.push((x, z));
                while let Some(cell) = stack.pop() {
                    found.cells += 1;
                    found.low = (found.low.0.min(cell.0), found.low.1.min(cell.1));
                    found.high = (found.high.0.max(cell.0), found.high.1.max(cell.1));
                    for (sx, sz) in STEPS {
                        let next = (cell.0 + sx, cell.1 + sz);
                        if grid.open(next) && piece[grid.index(next)] == 0 {
                            piece[grid.index(next)] = id;
                            stack.push(next);
                        }
                    }
                }
                pockets.push(found);
            }
        }
        Self {
            size,
            piece,
            pockets,
        }
    }

    /// The piece of a cell; `None` for a wall or outside.
    pub fn piece(&self, (x, z): Cell) -> Option<usize> {
        if !(0..self.size).contains(&x) || !(0..self.size).contains(&z) {
            return None;
        }
        let id = self.piece[x as usize + z as usize * self.size as usize];
        id.checked_sub(1).map(|id| id as usize)
    }

    /// The largest piece, the map's main ground; the first of the largest when two are as large.
    pub fn main(&self) -> Option<usize> {
        let largest = self.pockets.iter().map(|p| p.cells).max()?;
        self.pockets.iter().position(|p| p.cells == largest)
    }

    /// How many pieces there are.
    pub fn count(&self) -> usize {
        self.pockets.len()
    }

    pub fn get(&self, piece: usize) -> Option<&Pocket> {
        self.pockets.get(piece)
    }

    /// Every piece but the main one, the largest first, at most `most`.
    pub fn pockets(&self, most: usize) -> Vec<Pocket> {
        let main = self.main();
        let mut out: Vec<Pocket> = (self.pockets.iter().enumerate())
            .filter(|(i, _)| Some(*i) != main)
            .map(|(_, p)| p.clone())
            .collect();
        out.sort_by(|a, b| {
            b.cells
                .cmp(&a.cells)
                .then(a.at.1.cmp(&b.at.1))
                .then(a.at.0.cmp(&b.at.0))
        });
        out.truncate(most);
        out
    }
}

/// Sets (`wall`) or clears the cells `cells` (bit numbers, `x + z * size`) of `walls`; the number that changed. A cell
/// past the map or the bitmap is refused and nothing changes.
pub fn paint(walls: &mut [u8], size: u32, cells: &[u32], wall: bool) -> Result<usize> {
    let all = u64::from(size) * u64::from(size);
    let held = walls.len() as u64 * 8;
    if let Some(bad) = cells.iter().find(|&&c| u64::from(c) >= all.min(held)) {
        return Err(FormatError::invalid(format!(
            "walls: cell {bad} is not on a map {size} wide"
        )));
    }
    let mut changed = 0;
    for &cell in cells {
        let (byte, bit) = (cell as usize / 8, cell % 8);
        let was = walls[byte];
        walls[byte] = match wall {
            true => was | (1 << bit),
            false => was & !(1 << bit),
        };
        changed += usize::from(walls[byte] != was);
    }
    Ok(changed)
}

#[cfg(test)]
#[allow(clippy::unwrap_used, clippy::expect_used)]
mod tests;
