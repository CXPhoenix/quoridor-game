//! Hell-level search: iterative-deepening PVS with a transposition table,
//! killer and history move ordering, and a fixed node budget.
//!
//! Determinism rules (the verifier replays every move): integer arithmetic
//! only, no clocks, no hash maps, no state carried between moves. The
//! search is cut off by a node count, so the same position always produces
//! the same move on every target.

use crate::board::{Board, Move, Orientation, ANCHORS, SIZE};

const WIN: i32 = 1_000_000;
const RACE: i32 = 50_000;
const INF: i32 = i32::MAX - 1;
const PATH: i32 = 100;
const TEMPO: i32 = 50;
const TT_BITS: u32 = 16;
const MAX_PLY: usize = 64;
const MOVES: usize = 81 + 128;

#[derive(Clone, Copy, Debug)]
pub struct Limits {
    pub max_depth: u8,
    pub node_budget: u64,
    /// Evaluation weight of each wall in hand (a path step is worth 100).
    pub wall_value: i32,
    /// Late-move reductions for quiet walls.
    pub lmr: bool,
    /// Seeded evaluation jitter in ±`noise` (a path step is 100). It makes
    /// the AI's play depend on the session seed, so a winning transcript for
    /// one ticket does not replay under another.
    pub noise: i32,
}

#[derive(Clone, Copy, Default)]
struct Entry {
    key: u64,
    score: i32,
    best: u16,
    depth: u8,
    bound: u8, // 0 empty, 1 exact, 2 lower bound, 3 upper bound
}

fn index(m: Move) -> u16 {
    match m {
        Move::Pawn(c) => (c.row * SIZE + c.col) as u16,
        Move::Wall { row, col, orientation } => {
            81 + ((row * ANCHORS + col) as u16) * 2 + (orientation == Orientation::Vertical) as u16
        }
    }
}

/// Static evaluation from the side to move's point of view.
pub(crate) fn evaluate(b: &Board, wall: i32) -> i32 {
    let me = b.to_move();
    let op = 1 - me;
    let (Some(dm), Some(dop)) = (b.distance(me), b.distance(op)) else { return 0 };
    let (dm, dop) = (dm as i32, dop as i32);
    let (wm, wo) = (b.walls_left(me) as i32, b.walls_left(op) as i32);
    // Pure races. The side to move reaches first on a tie; jumps can shift
    // this by a step, which the search corrects near the end.
    if wo == 0 && dm <= dop {
        return RACE + PATH * (dop - dm) + wall * wm;
    }
    if wm == 0 && dop < dm {
        return -RACE - PATH * (dm - dop) - wall * wo;
    }
    PATH * (dop - dm) + wall * (wm - wo) + TEMPO
}

fn push(seen: &mut [bool; 128], out: &mut Vec<(u8, u8, Orientation)>, r: i8, c: i8, o: Orientation) {
    if r < 0 || c < 0 || r as u8 >= ANCHORS || c as u8 >= ANCHORS {
        return;
    }
    let i = (r as usize * ANCHORS as usize + c as usize) * 2 + (o == Orientation::Vertical) as usize;
    if !seen[i] {
        seen[i] = true;
        out.push((r as u8, c as u8, o));
    }
}

/// Wall anchors that cut an edge of `who`'s shortest path, and (when
/// `offset`) the anchors one step beside those cuts, which pre-empt them.
fn path_anchors(b: &Board, who: u8, offset: bool, seen: &mut [bool; 128], out: &mut Vec<(u8, u8, Orientation)>) {
    use Orientation::*;
    let mut prev = b.pawn(who);
    for cell in b.shortest_path(who) {
        let (r0, c0, r1, c1) = (prev.row as i8, prev.col as i8, cell.row as i8, cell.col as i8);
        if c0 == c1 {
            let r = r0.min(r1);
            if offset {
                push(seen, out, r, c0 - 2, Horizontal);
                push(seen, out, r, c0 + 1, Horizontal);
            } else {
                push(seen, out, r, c0, Horizontal);
                push(seen, out, r, c0 - 1, Horizontal);
            }
        } else {
            let c = c0.min(c1);
            if offset {
                push(seen, out, r0 - 2, c, Vertical);
                push(seen, out, r0 + 1, c, Vertical);
            } else {
                push(seen, out, r0, c, Vertical);
                push(seen, out, r0 - 1, c, Vertical);
            }
        }
        prev = cell;
    }
}

/// Pawn moves plus the walls worth considering: cuts of the opponent's
/// path, pre-emptive blocks beside my own path, walls around both pawns and
/// walls extending existing ones. Walls are only checked for overlap here;
/// the caller rejects any that seal a player in.
fn generate(b: &Board) -> Vec<Move> {
    use Orientation::*;
    let me = b.to_move();
    let mut out: Vec<Move> = b.pawn_moves().into_iter().map(Move::Pawn).collect();
    if b.walls_left(me) == 0 {
        return out;
    }
    let mut seen = [false; 128];
    let mut a = Vec::with_capacity(64);
    path_anchors(b, 1 - me, false, &mut seen, &mut a);
    path_anchors(b, me, true, &mut seen, &mut a);
    for p in [1 - me, me] {
        let c = b.pawn(p);
        for dr in -1..=0i8 {
            for dc in -1..=0i8 {
                for o in [Horizontal, Vertical] {
                    push(&mut seen, &mut a, c.row as i8 + dr, c.col as i8 + dc, o);
                }
            }
        }
    }
    for r in 0..ANCHORS as i8 {
        for c in 0..ANCHORS as i8 {
            if b.has_wall(r as u8, c as u8, Horizontal) {
                for (dr, dc, o) in [(0, -2, Horizontal), (0, 2, Horizontal), (0, -1, Vertical), (0, 1, Vertical)] {
                    push(&mut seen, &mut a, r + dr, c + dc, o);
                }
            }
            if b.has_wall(r as u8, c as u8, Vertical) {
                for (dr, dc, o) in [(-2, 0, Vertical), (2, 0, Vertical), (-1, 0, Horizontal), (1, 0, Horizontal)] {
                    push(&mut seen, &mut a, r + dr, c + dc, o);
                }
            }
        }
    }
    out.extend(
        a.into_iter()
            .filter(|&(r, c, o)| b.wall_fits(r, c, o))
            .map(|(row, col, orientation)| Move::Wall { row, col, orientation }),
    );
    out
}

struct Search {
    tt: Vec<Entry>,
    killers: [[u16; 2]; MAX_PLY],
    history: [i32; MOVES],
    nodes: u64,
    budget: u64,
    aborted: bool,
    wall: i32,
    lmr: bool,
    noise: i32,
    seed: u64,
}

impl Search {
    fn new(l: Limits, seed: u64) -> Self {
        Search {
            tt: vec![Entry::default(); 1 << TT_BITS],
            killers: [[u16::MAX; 2]; MAX_PLY],
            history: [0; MOVES],
            nodes: 0,
            budget: l.node_budget,
            aborted: false,
            wall: l.wall_value,
            lmr: l.lmr,
            noise: l.noise,
            seed,
        }
    }

    /// Legal moves in search order, each with its "gain": for a wall, how
    /// much it lengthens the opponent's path (doubled) minus how much it
    /// lengthens mine; for a pawn move, how much closer it brings me.
    /// Walls that would seal a player in are dropped here.
    fn leaf(&self, b: &Board) -> i32 {
        let base = evaluate(b, self.wall);
        if self.noise <= 0 {
            return base;
        }
        let mut r = crate::ai::Rng::for_ply(self.seed ^ b.key(), 0);
        base + r.below(2 * self.noise as u32 + 1) as i32 - self.noise
    }

    fn ordered(&self, b: &Board, ply: usize, tt_move: Option<u16>) -> Vec<(Move, i32)> {
        let me = b.to_move();
        let op = 1 - me;
        let (dm, dop) = (b.distance(me).unwrap_or(99) as i32, b.distance(op).unwrap_or(99) as i32);
        let killers = self.killers[ply.min(MAX_PLY - 1)];
        let mut scored: Vec<(i64, u16, Move, i32)> = Vec::with_capacity(48);
        for m in generate(b) {
            let mut nb = b.clone();
            nb.apply_unchecked(m);
            let i = index(m);
            let gain;
            let mut s = match m {
                Move::Pawn(_) => {
                    gain = dm - nb.distance(me).unwrap_or(99) as i32;
                    if gain > 0 { 1i64 << 34 } else { (1i64 << 30) + gain as i64 }
                }
                Move::Wall { .. } => {
                    let (Some(nm), Some(no)) = (nb.distance(me), nb.distance(op)) else { continue };
                    gain = 2 * (no as i32 - dop) - (nm as i32 - dm);
                    let h = (self.history[i as usize] as i64).min((1 << 20) - 1);
                    if gain > 0 { (1i64 << 32) + ((gain as i64) << 20) + h } else { h }
                }
            };
            if Some(i) == tt_move {
                s = 1 << 40;
            } else if killers.contains(&i) {
                s = s.max(1 << 36);
            }
            scored.push((s, i, m, gain));
        }
        // Ties fall back to the move index, so the order is fully determined.
        scored.sort_by(|x, y| y.0.cmp(&x.0).then(x.1.cmp(&y.1)));
        scored.into_iter().map(|(_, _, m, g)| (m, g)).collect()
    }

    /// Returns (score, best move index). `ply` 0 is the root.
    fn negamax(&mut self, b: &Board, depth: u8, ply: usize, mut alpha: i32, beta: i32) -> (i32, u16) {
        self.nodes += 1;
        if self.nodes > self.budget {
            self.aborted = true;
            return (0, u16::MAX);
        }
        if b.winner().is_some() {
            // The previous mover reached their goal.
            return (-(WIN - ply as i32), u16::MAX);
        }
        if depth == 0 {
            return (self.leaf(b), u16::MAX);
        }
        let key = b.key();
        let slot = (key as usize) & ((1 << TT_BITS) - 1);
        let e = self.tt[slot];
        let mut tt_move = None;
        if e.bound != 0 && e.key == key {
            tt_move = Some(e.best);
            if e.depth >= depth && ply > 0 {
                match e.bound {
                    1 => return (e.score, e.best),
                    2 if e.score >= beta => return (e.score, e.best),
                    3 if e.score <= alpha => return (e.score, e.best),
                    _ => {}
                }
            }
        }
        let alpha0 = alpha;
        let (mut best, mut best_i) = (-INF, u16::MAX);
        let mut first = true;
        for (n, (m, gain)) in self.ordered(b, ply, tt_move).into_iter().enumerate() {
            let mut nb = b.clone();
            nb.apply_unchecked(m);
            let s = if first {
                -self.negamax(&nb, depth - 1, ply + 1, -beta, -alpha).0
            } else {
                // Late, quiet walls (no net cut) get a reduced null-window look first.
                let reduce = self.lmr && depth >= 3 && n >= 4 && gain <= 0 && matches!(m, Move::Wall { .. });
                let mut s = if reduce {
                    -self.negamax(&nb, depth - 3, ply + 1, -alpha - 1, -alpha).0
                } else {
                    alpha + 1
                };
                if s > alpha && !self.aborted {
                    s = -self.negamax(&nb, depth - 1, ply + 1, -alpha - 1, -alpha).0;
                }
                if s > alpha && s < beta && !self.aborted {
                    s = -self.negamax(&nb, depth - 1, ply + 1, -beta, -alpha).0;
                }
                s
            };
            if self.aborted {
                return (0, u16::MAX);
            }
            first = false;
            let i = index(m);
            if s > best {
                best = s;
                best_i = i;
            }
            if s > alpha {
                alpha = s;
            }
            if alpha >= beta {
                if let Move::Wall { .. } = m {
                    let k = &mut self.killers[ply.min(MAX_PLY - 1)];
                    if k[0] != i {
                        k[1] = k[0];
                        k[0] = i;
                    }
                    self.history[i as usize] += depth as i32 * depth as i32;
                }
                break;
            }
        }
        if best == -INF {
            return (evaluate(b, self.wall), u16::MAX);
        }
        let bound = if best <= alpha0 { 3 } else if best >= beta { 2 } else { 1 };
        self.tt[slot] = Entry { key, score: best, best: best_i, depth, bound };
        (best, best_i)
    }
}

fn from_index(b: &Board, i: u16) -> Option<Move> {
    generate(b).into_iter().find(|&m| index(m) == i)
}

/// Best move for the side to move within `limits`, or `None` when the
/// game is over or no move exists.
pub fn best_move(b: &Board, limits: Limits, seed: u64) -> Option<Move> {
    search(b, limits, seed).best
}

/// What a search found, for tuning and diagnostics.
#[derive(Clone, Copy, Debug)]
pub struct SearchInfo {
    pub best: Option<Move>,
    pub score: i32,
    /// Deepest fully completed iteration.
    pub depth: u8,
    pub nodes: u64,
}

pub fn search(b: &Board, limits: Limits, seed: u64) -> SearchInfo {
    let mut info = SearchInfo { best: None, score: 0, depth: 0, nodes: 0 };
    if b.winner().is_some() {
        return info;
    }
    let mut s = Search::new(limits, seed);
    for depth in 1..=limits.max_depth {
        let (score, i) = s.negamax(b, depth, 0, -INF, INF);
        if s.aborted {
            break;
        }
        info.best = from_index(b, i).or(info.best);
        info.score = score;
        info.depth = depth;
        if score.abs() >= WIN - MAX_PLY as i32 {
            break; // forced result found
        }
    }
    info.nodes = s.nodes;
    if info.best.is_none() {
        info.best = b.legal_moves().into_iter().next();
    }
    info
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::board::Cell;

    #[test]
    fn index_is_unique() {
        let mut seen = [false; MOVES];
        let b = Board::new();
        for m in b.legal_moves() {
            let i = index(m) as usize;
            assert!(!seen[i]);
            seen[i] = true;
        }
    }

    #[test]
    fn takes_an_immediate_win() {
        // Walk the human to row 1 while the AI shuffles along row 0.
        let mut b = Board::new();
        for (h, a) in [(7, 3), (6, 4), (5, 3), (4, 4), (3, 3), (2, 4), (1, 3)].iter().map(|&(hr, ac)| ((hr, 4), (0, ac))) {
            b.play(Move::Pawn(Cell::new(h.0, h.1))).unwrap();
            b.play(Move::Pawn(Cell::new(a.0, a.1))).unwrap();
        }
        let m = best_move(&b, Limits { max_depth: 6, node_budget: 50_000, wall_value: 14, lmr: true, noise: 0 }, 1).unwrap();
        assert_eq!(m, Move::Pawn(Cell::new(0, 4)));
    }

    #[test]
    fn same_answer_twice() {
        let mut b = Board::new();
        b.play(Move::Pawn(Cell::new(7, 4))).unwrap();
        let l = Limits { max_depth: 10, node_budget: 20_000, wall_value: 14, lmr: true, noise: 0 };
        assert_eq!(best_move(&b, l, 7), best_move(&b, l, 7));
    }

    #[test]
    fn returned_move_is_legal() {
        let mut b = Board::new();
        let l = Limits { max_depth: 10, node_budget: 20_000, wall_value: 14, lmr: true, noise: 0 };
        for _ in 0..20 {
            let Some(m) = best_move(&b, l, 3) else { break };
            b.play(m).expect("search returned an illegal move");
            if b.winner().is_some() {
                break;
            }
        }
    }

    /// Plain full-width negamax over the same moves and evaluation.
    fn reference(b: &Board, depth: u8, ply: i32) -> i32 {
        if b.winner().is_some() {
            return -(WIN - ply);
        }
        if depth == 0 {
            return evaluate(b, 14);
        }
        let mut best = -INF;
        for m in generate(b) {
            let mut nb = b.clone();
            nb.apply_unchecked(m);
            if nb.distance(0).is_none() || nb.distance(1).is_none() {
                continue;
            }
            best = best.max(-reference(&nb, depth - 1, ply + 1));
        }
        if best == -INF { evaluate(b, 14) } else { best }
    }

    #[test]
    fn search_without_reductions_matches_reference() {
        let mut b = Board::new();
        let script = ["e2", "e8", "e3", "e7", "d6h", "c3h", "e4", "f6v"];
        for (k, t) in script.iter().enumerate() {
            b.play(crate::notation::parse_move(t).unwrap()).unwrap();
            if k % 2 == 1 {
                for depth in 1..=3u8 {
                    let mut s = Search::new(Limits { max_depth: depth, node_budget: u64::MAX, wall_value: 14, lmr: false, noise: 0 }, 0);
                    let got = s.negamax(&b, depth, 0, -INF, INF).0;
                    assert_eq!(got, reference(&b, depth, 0), "after {} moves, depth {depth}", k + 1);
                }
            }
        }
    }
}
