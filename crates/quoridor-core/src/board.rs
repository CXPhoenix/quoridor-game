//! Quoridor rules on a 9x9 board with 10 walls per player.
//!
//! Coordinates: `row` 0 is the top edge, `col` 0 the left edge. Player 0 (the
//! human, moves first) starts at row 8 and must reach row 0; player 1 (the AI)
//! starts at row 0 and must reach row 8.
//!
//! Walls sit on an 8x8 grid of anchors. A horizontal wall at anchor (r, c)
//! blocks movement between rows r and r+1 for columns c and c+1. A vertical
//! wall at anchor (r, c) blocks movement between columns c and c+1 for rows r
//! and r+1. Two walls conflict when they overlap or cross at the same anchor.

pub const SIZE: u8 = 9;
pub const ANCHORS: u8 = SIZE - 1;
pub const WALLS_PER_PLAYER: u8 = 10;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct Cell {
    pub row: u8,
    pub col: u8,
}

impl Cell {
    pub const fn new(row: u8, col: u8) -> Self {
        Cell { row, col }
    }
    fn index(self) -> usize {
        self.row as usize * SIZE as usize + self.col as usize
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Orientation {
    Horizontal,
    Vertical,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Move {
    Pawn(Cell),
    Wall { row: u8, col: u8, orientation: Orientation },
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum MoveError {
    GameOver,
    IllegalPawnMove,
    OutOfRange,
    NoWallsLeft,
    WallConflict,
    WallBlocksPath,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Dir {
    Up,
    Down,
    Left,
    Right,
}

const DIRS: [Dir; 4] = [Dir::Up, Dir::Down, Dir::Left, Dir::Right];

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Board {
    pawns: [Cell; 2],
    walls_left: [u8; 2],
    h_walls: u64,
    v_walls: u64,
    to_move: u8,
    ply: u32,
}

impl Default for Board {
    fn default() -> Self {
        Self::new()
    }
}

fn bit(row: u8, col: u8) -> u64 {
    1u64 << (row as u32 * ANCHORS as u32 + col as u32)
}

impl Board {
    pub fn new() -> Self {
        Board {
            pawns: [Cell::new(SIZE - 1, SIZE / 2), Cell::new(0, SIZE / 2)],
            walls_left: [WALLS_PER_PLAYER; 2],
            h_walls: 0,
            v_walls: 0,
            to_move: 0,
            ply: 0,
        }
    }

    pub fn pawn(&self, player: u8) -> Cell {
        self.pawns[player as usize]
    }
    pub fn walls_left(&self, player: u8) -> u8 {
        self.walls_left[player as usize]
    }
    pub fn to_move(&self) -> u8 {
        self.to_move
    }
    pub fn ply(&self) -> u32 {
        self.ply
    }
    pub fn has_wall(&self, row: u8, col: u8, o: Orientation) -> bool {
        row < ANCHORS
            && col < ANCHORS
            && match o {
                Orientation::Horizontal => self.h_walls & bit(row, col) != 0,
                Orientation::Vertical => self.v_walls & bit(row, col) != 0,
            }
    }

    pub fn goal_row(player: u8) -> u8 {
        if player == 0 {
            0
        } else {
            SIZE - 1
        }
    }

    /// The player who has reached their goal row, if any.
    pub fn winner(&self) -> Option<u8> {
        (0..2).find(|&p| self.pawns[p as usize].row == Self::goal_row(p))
    }

    fn h(&self, row: i8, col: i8) -> bool {
        row >= 0 && col >= 0 && (row as u8) < ANCHORS && (col as u8) < ANCHORS && self.h_walls & bit(row as u8, col as u8) != 0
    }
    fn v(&self, row: i8, col: i8) -> bool {
        row >= 0 && col >= 0 && (row as u8) < ANCHORS && (col as u8) < ANCHORS && self.v_walls & bit(row as u8, col as u8) != 0
    }

    /// The neighbouring cell in `dir`, or `None` at the edge or behind a wall.
    fn step(&self, c: Cell, dir: Dir) -> Option<Cell> {
        let (r, k) = (c.row as i8, c.col as i8);
        match dir {
            Dir::Up => (r > 0 && !self.h(r - 1, k) && !self.h(r - 1, k - 1)).then(|| Cell::new(c.row - 1, c.col)),
            Dir::Down => (r < SIZE as i8 - 1 && !self.h(r, k) && !self.h(r, k - 1)).then(|| Cell::new(c.row + 1, c.col)),
            Dir::Left => (k > 0 && !self.v(r, k - 1) && !self.v(r - 1, k - 1)).then(|| Cell::new(c.row, c.col - 1)),
            Dir::Right => (k < SIZE as i8 - 1 && !self.v(r, k) && !self.v(r - 1, k)).then(|| Cell::new(c.row, c.col + 1)),
        }
    }

    /// Legal pawn destinations for the player to move, including jumps.
    pub fn pawn_moves(&self) -> Vec<Cell> {
        let me = self.pawns[self.to_move as usize];
        let opp = self.pawns[1 - self.to_move as usize];
        let mut out = Vec::with_capacity(5);
        for dir in DIRS {
            let Some(n) = self.step(me, dir) else { continue };
            if n != opp {
                out.push(n);
                continue;
            }
            if let Some(j) = self.step(opp, dir) {
                out.push(j);
            } else {
                let sides = match dir {
                    Dir::Up | Dir::Down => [Dir::Left, Dir::Right],
                    Dir::Left | Dir::Right => [Dir::Up, Dir::Down],
                };
                for s in sides {
                    if let Some(d) = self.step(opp, s) {
                        out.push(d);
                    }
                }
            }
        }
        out
    }

    /// Shortest path length (in steps, ignoring pawns) for `player` to reach
    /// the goal row, or `None` if unreachable.
    pub fn distance(&self, player: u8) -> Option<u8> {
        self.distance_from(self.pawns[player as usize], Self::goal_row(player))
    }

    fn distance_from(&self, start: Cell, goal_row: u8) -> Option<u8> {
        if start.row == goal_row {
            return Some(0);
        }
        let mut dist = [u8::MAX; (SIZE * SIZE) as usize];
        let mut queue = [Cell::new(0, 0); (SIZE * SIZE) as usize];
        let (mut head, mut tail) = (0, 0);
        dist[start.index()] = 0;
        queue[tail] = start;
        tail += 1;
        while head < tail {
            let c = queue[head];
            head += 1;
            let d = dist[c.index()];
            for dir in DIRS {
                if let Some(n) = self.step(c, dir) {
                    if dist[n.index()] == u8::MAX {
                        if n.row == goal_row {
                            return Some(d + 1);
                        }
                        dist[n.index()] = d + 1;
                        queue[tail] = n;
                        tail += 1;
                    }
                }
            }
        }
        None
    }

    /// Cells along one shortest path for `player` (excluding the start), in
    /// a deterministic order. Empty when already at the goal or unreachable.
    pub fn shortest_path(&self, player: u8) -> Vec<Cell> {
        let start = self.pawns[player as usize];
        let goal = Self::goal_row(player);
        let mut prev = [u8::MAX; (SIZE * SIZE) as usize];
        let mut seen = [false; (SIZE * SIZE) as usize];
        let mut queue = std::collections::VecDeque::new();
        seen[start.index()] = true;
        queue.push_back(start);
        let mut end = None;
        while let Some(c) = queue.pop_front() {
            if c.row == goal {
                end = Some(c);
                break;
            }
            for dir in DIRS {
                if let Some(n) = self.step(c, dir) {
                    if !seen[n.index()] {
                        seen[n.index()] = true;
                        prev[n.index()] = c.index() as u8;
                        queue.push_back(n);
                    }
                }
            }
        }
        let mut path = Vec::new();
        let mut cur = match end {
            Some(e) if e != start => e,
            _ => return path,
        };
        while cur != start {
            path.push(cur);
            let p = prev[cur.index()] as usize;
            cur = Cell::new((p / SIZE as usize) as u8, (p % SIZE as usize) as u8);
        }
        path.reverse();
        path
    }

    fn wall_conflicts(&self, row: u8, col: u8, o: Orientation) -> bool {
        let (r, c) = (row as i8, col as i8);
        if self.h(r, c) || self.v(r, c) {
            return true;
        }
        match o {
            Orientation::Horizontal => self.h(r, c - 1) || self.h(r, c + 1),
            Orientation::Vertical => self.v(r - 1, c) || self.v(r + 1, c),
        }
    }

    fn with_wall(&self, row: u8, col: u8, o: Orientation) -> Board {
        let mut b = self.clone();
        match o {
            Orientation::Horizontal => b.h_walls |= bit(row, col),
            Orientation::Vertical => b.v_walls |= bit(row, col),
        }
        b
    }

    /// Cheap part of the wall check: in range, a wall left, no overlap or
    /// crossing. Does not check that both players can still reach their goal.
    pub fn wall_fits(&self, row: u8, col: u8, o: Orientation) -> bool {
        row < ANCHORS && col < ANCHORS && self.walls_left[self.to_move as usize] > 0 && !self.wall_conflicts(row, col, o)
    }

    /// A 64-bit position key (same on every target) for transposition tables.
    pub fn key(&self) -> u64 {
        fn mix(mut z: u64) -> u64 {
            z = (z ^ (z >> 30)).wrapping_mul(0xBF58_476D_1CE4_E5B9);
            z = (z ^ (z >> 27)).wrapping_mul(0x94D0_49BB_1331_11EB);
            z ^ (z >> 31)
        }
        let small = (self.pawns[0].index() as u64)
            | (self.pawns[1].index() as u64) << 8
            | (self.walls_left[0] as u64) << 16
            | (self.walls_left[1] as u64) << 24
            | (self.to_move as u64) << 32;
        mix(mix(mix(self.h_walls).wrapping_add(self.v_walls)).wrapping_add(small))
    }

    /// Checks a wall placement for the player to move.
    pub fn check_wall(&self, row: u8, col: u8, o: Orientation) -> Result<(), MoveError> {
        if row >= ANCHORS || col >= ANCHORS {
            return Err(MoveError::OutOfRange);
        }
        if self.walls_left[self.to_move as usize] == 0 {
            return Err(MoveError::NoWallsLeft);
        }
        if self.wall_conflicts(row, col, o) {
            return Err(MoveError::WallConflict);
        }
        let b = self.with_wall(row, col, o);
        if b.distance(0).is_none() || b.distance(1).is_none() {
            return Err(MoveError::WallBlocksPath);
        }
        Ok(())
    }

    /// All legal wall placements for the player to move.
    pub fn wall_moves(&self) -> Vec<Move> {
        let mut out = Vec::new();
        if self.walls_left[self.to_move as usize] == 0 {
            return out;
        }
        for row in 0..ANCHORS {
            for col in 0..ANCHORS {
                for o in [Orientation::Horizontal, Orientation::Vertical] {
                    if self.check_wall(row, col, o).is_ok() {
                        out.push(Move::Wall { row, col, orientation: o });
                    }
                }
            }
        }
        out
    }

    pub fn legal_moves(&self) -> Vec<Move> {
        if self.winner().is_some() {
            return Vec::new();
        }
        let mut out: Vec<Move> = self.pawn_moves().into_iter().map(Move::Pawn).collect();
        out.extend(self.wall_moves());
        out
    }

    pub fn is_legal(&self, m: Move) -> Result<(), MoveError> {
        if self.winner().is_some() {
            return Err(MoveError::GameOver);
        }
        match m {
            Move::Pawn(c) => {
                if c.row >= SIZE || c.col >= SIZE {
                    Err(MoveError::OutOfRange)
                } else if self.pawn_moves().contains(&c) {
                    Ok(())
                } else {
                    Err(MoveError::IllegalPawnMove)
                }
            }
            Move::Wall { row, col, orientation } => self.check_wall(row, col, orientation),
        }
    }

    /// Applies a move after validating it.
    pub fn play(&mut self, m: Move) -> Result<(), MoveError> {
        self.is_legal(m)?;
        self.apply_unchecked(m);
        Ok(())
    }

    /// Applies a move produced by the AI (always legal by construction).
    pub fn apply_ai(&mut self, m: Move) {
        debug_assert!(self.is_legal(m).is_ok());
        self.apply_unchecked(m);
    }

    /// Applies a move that the caller already knows is legal.
    pub(crate) fn apply_unchecked(&mut self, m: Move) {
        let p = self.to_move as usize;
        match m {
            Move::Pawn(c) => self.pawns[p] = c,
            Move::Wall { row, col, orientation } => {
                match orientation {
                    Orientation::Horizontal => self.h_walls |= bit(row, col),
                    Orientation::Vertical => self.v_walls |= bit(row, col),
                }
                self.walls_left[p] -= 1;
            }
        }
        self.to_move = 1 - self.to_move;
        self.ply += 1;
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use Orientation::*;

    #[test]
    fn opening_has_three_pawn_moves_and_all_walls() {
        let b = Board::new();
        assert_eq!(b.pawn_moves().len(), 3);
        assert_eq!(b.wall_moves().len(), 128);
        assert_eq!(b.distance(0), Some(8));
        assert_eq!(b.distance(1), Some(8));
    }

    #[test]
    fn horizontal_wall_blocks_vertical_step() {
        let mut b = Board::new();
        b.play(Move::Wall { row: 7, col: 4, orientation: Horizontal }).unwrap();
        // human at (8,4) can no longer move up
        b.to_move = 0;
        assert!(!b.pawn_moves().contains(&Cell::new(7, 4)));
    }

    #[test]
    fn overlapping_and_crossing_walls_conflict() {
        let mut b = Board::new();
        b.play(Move::Wall { row: 3, col: 3, orientation: Horizontal }).unwrap();
        assert_eq!(b.check_wall(3, 4, Horizontal), Err(MoveError::WallConflict));
        assert_eq!(b.check_wall(3, 2, Horizontal), Err(MoveError::WallConflict));
        assert_eq!(b.check_wall(3, 3, Vertical), Err(MoveError::WallConflict));
        assert!(b.check_wall(3, 5, Horizontal).is_ok());
        assert!(b.check_wall(2, 3, Vertical).is_ok());
    }

    #[test]
    fn straight_jump_and_diagonal_jump() {
        let mut b = Board::new();
        b.pawns = [Cell::new(5, 4), Cell::new(4, 4)];
        assert!(b.pawn_moves().contains(&Cell::new(3, 4)));
        b.h_walls |= bit(3, 4); // wall behind the opponent
        let m = b.pawn_moves();
        assert!(!m.contains(&Cell::new(3, 4)));
        assert!(m.contains(&Cell::new(4, 3)) && m.contains(&Cell::new(4, 5)));
    }

    #[test]
    fn wall_that_seals_a_player_is_rejected() {
        let mut b = Board::new();
        b.pawns = [Cell::new(8, 0), Cell::new(0, 8)];
        b.h_walls |= bit(7, 0); // blocks (8,0)-(7,0) and (8,1)-(7,1)
        b.walls_left = [10, 10];
        // a vertical wall right of col 1 on rows 7..8 would seal the corner
        assert_eq!(b.check_wall(7, 1, Vertical), Err(MoveError::WallBlocksPath));
    }

    #[test]
    fn reaching_goal_row_wins() {
        let mut b = Board::new();
        b.pawns[0] = Cell::new(1, 0);
        b.play(Move::Pawn(Cell::new(0, 0))).unwrap();
        assert_eq!(b.winner(), Some(0));
        assert_eq!(b.legal_moves().len(), 0);
    }
}
