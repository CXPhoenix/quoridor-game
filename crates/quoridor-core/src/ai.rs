//! Deterministic Quoridor AI.
//!
//! Every decision is a pure function of the board, the difficulty and the
//! session seed. All arithmetic is integer, so the native verifier and the
//! WASM build in the browser choose exactly the same move.

use crate::board::{Board, Move};

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Difficulty {
    Novice,
    Veteran,
    Hell,
}

impl Difficulty {
    pub fn as_str(self) -> &'static str {
        match self {
            Difficulty::Novice => "novice",
            Difficulty::Veteran => "veteran",
            Difficulty::Hell => "hell",
        }
    }
    pub fn parse(s: &str) -> Option<Self> {
        match s {
            "novice" => Some(Difficulty::Novice),
            "veteran" => Some(Difficulty::Veteran),
            "hell" => Some(Difficulty::Hell),
            _ => None,
        }
    }
}

/// SplitMix64: small, fast and identical on every target.
pub struct Rng(u64);

impl Rng {
    pub fn for_ply(seed: u64, ply: u32) -> Self {
        Rng(seed ^ (ply as u64).wrapping_mul(0x9E37_79B9_7F4A_7C15))
    }
    pub fn next_u64(&mut self) -> u64 {
        self.0 = self.0.wrapping_add(0x9E37_79B9_7F4A_7C15);
        let mut z = self.0;
        z = (z ^ (z >> 30)).wrapping_mul(0xBF58_476D_1CE4_E5B9);
        z = (z ^ (z >> 27)).wrapping_mul(0x94D0_49BB_1331_11EB);
        z ^ (z >> 31)
    }
    pub fn below(&mut self, n: u32) -> u32 {
        (self.next_u64() % n as u64) as u32
    }
}

/// Hell's search budget. Changing it changes every Hell move, so tickets
/// issued before a change will no longer verify.
pub const HELL_LIMITS: crate::search::Limits = crate::search::Limits { max_depth: 32, node_budget: 60_000, wall_value: 130, lmr: true, noise: 10 };
/// Novice: a one-ply look with heavy seeded jitter (±4.5 path steps), so it
/// often picks a merely decent move instead of the best one.
pub const HELL_OPENING_PLIES: u32 = 12;
pub const HELL_OPENING_NOISE: i32 = 40;

pub const NOVICE_LIMITS: crate::search::Limits = crate::search::Limits { max_depth: 1, node_budget: u64::MAX, wall_value: 60, lmr: false, noise: 450 };
/// Veteran: a fixed three-ply search (no node cut-off, no reductions).
pub const VETERAN_LIMITS: crate::search::Limits = crate::search::Limits { max_depth: 3, node_budget: u64::MAX, wall_value: 130, lmr: false, noise: 6 };
/// Picks the AI move for the player to move, or `None` when the game is over
/// or the player has no legal move at all.
pub fn choose_move(b: &Board, difficulty: Difficulty, seed: u64) -> Option<Move> {
    if b.winner().is_some() || b.legal_moves().is_empty() {
        return None;
    }
    Some(match difficulty {
        Difficulty::Novice => crate::search::best_move(b, NOVICE_LIMITS, seed)?,
        // Veteran looks exactly three plies ahead (its move, the reply, its
        // next move) with Hell's move generator and evaluation.
        Difficulty::Veteran => crate::search::best_move(b, VETERAN_LIMITS, seed)?,
        Difficulty::Hell => {
            // Extra jitter in the opening makes each ticket's game diverge
            // early, so a line prepared against one seed goes stale.
            let limits = if b.ply() < HELL_OPENING_PLIES {
                crate::search::Limits { noise: HELL_OPENING_NOISE, ..HELL_LIMITS }
            } else {
                HELL_LIMITS
            };
            crate::search::best_move(b, limits, seed)?
        }
    })
}
