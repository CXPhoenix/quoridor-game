//! Replays a game from the human's moves alone.
//!
//! The AI's replies are recomputed from the seed, so a transcript carries no
//! AI moves that a client could forge.

use crate::ai::{choose_move, Difficulty};
use crate::board::{Board, Move, MoveError};

/// Games longer than this many plies end in a draw.
pub const MAX_PLIES: u32 = 200;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Outcome {
    HumanWins,
    AiWins,
    Draw,
    /// The transcript ended before the game did.
    InProgress,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ReplayError {
    /// Human move number `index` (0-based) was illegal.
    Illegal { index: usize, reason: MoveError },
    /// Moves were submitted after the game had ended.
    TrailingMoves { index: usize },
}

#[derive(Clone, Debug)]
pub struct Replay {
    pub outcome: Outcome,
    pub board: Board,
    pub ai_moves: Vec<Move>,
}

pub fn replay(seed: u64, difficulty: Difficulty, human: &[Move]) -> Result<Replay, ReplayError> {
    let mut board = Board::new();
    let mut ai_moves = Vec::with_capacity(human.len());
    let mut finished: Option<Outcome> = None;
    for (index, &m) in human.iter().enumerate() {
        if finished.is_some() {
            return Err(ReplayError::TrailingMoves { index });
        }
        board.play(m).map_err(|reason| ReplayError::Illegal { index, reason })?;
        if board.winner() == Some(0) {
            finished = Some(Outcome::HumanWins);
            continue;
        }
        match choose_move(&board, difficulty, seed) {
            Some(reply) => {
                board.apply_ai(reply);
                ai_moves.push(reply);
                if board.winner() == Some(1) {
                    finished = Some(Outcome::AiWins);
                }
            }
            None => finished = Some(Outcome::Draw),
        }
        if finished.is_none() && board.ply() >= MAX_PLIES {
            finished = Some(Outcome::Draw);
        }
    }
    Ok(Replay { outcome: finished.unwrap_or(Outcome::InProgress), board, ai_moves })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::board::Cell;
    use crate::notation::parse_move;

    fn moves(s: &str) -> Vec<Move> {
        s.split_whitespace().map(|t| parse_move(t).unwrap()).collect()
    }

    #[test]
    fn empty_transcript_is_in_progress() {
        let r = replay(1, Difficulty::Hell, &[]).unwrap();
        assert_eq!(r.outcome, Outcome::InProgress);
    }

    #[test]
    fn illegal_first_move_is_rejected() {
        let e = replay(1, Difficulty::Novice, &moves("e3")).unwrap_err();
        assert_eq!(e, ReplayError::Illegal { index: 0, reason: MoveError::IllegalPawnMove });
    }

    #[test]
    fn replay_is_deterministic_and_matches_live_play() {
        for d in [Difficulty::Novice, Difficulty::Veteran, Difficulty::Hell] {
            let mut b = Board::new();
            let mut human = Vec::new();
            for _ in 0..6 {
                // human just walks straight ahead
                let me = b.pawn(0);
                let m = Move::Pawn(Cell::new(me.row - 1, me.col));
                if b.is_legal(m).is_err() {
                    break;
                }
                b.play(m).unwrap();
                human.push(m);
                if b.winner().is_some() {
                    break;
                }
                let reply = choose_move(&b, d, 42).unwrap();
                b.apply_ai(reply);
                if b.winner().is_some() {
                    break;
                }
            }
            let r1 = replay(42, d, &human).unwrap();
            let r2 = replay(42, d, &human).unwrap();
            assert_eq!(r1.board, b);
            assert_eq!(r1.ai_moves, r2.ai_moves);
        }
    }

    #[test]
    fn moves_after_the_end_are_rejected() {
        // Novice with seed search: find a game the AI wins against a passive human, then append.
        let mut b = Board::new();
        let mut human = Vec::new();
        // Human shuffles sideways forever; the AI eventually reaches row 8.
        while b.winner().is_none() && b.ply() < MAX_PLIES {
            let m = b.legal_moves().into_iter().find(|m| matches!(m, Move::Pawn(c) if c.row == b.pawn(0).row)).unwrap();
            b.play(m).unwrap();
            human.push(m);
            if let Some(r) = choose_move(&b, Difficulty::Hell, 7) {
                b.apply_ai(r);
            }
        }
        let r = replay(7, Difficulty::Hell, &human).unwrap();
        assert_eq!(r.outcome, Outcome::AiWins);
        let mut extra = human.clone();
        extra.push(human[0]);
        assert_eq!(replay(7, Difficulty::Hell, &extra).unwrap_err(), ReplayError::TrailingMoves { index: human.len() });
    }

    #[test]
    fn hell_play_depends_on_the_seed() {
        // A transcript prepared under one seed must not replay identically
        // under another, or one winning line would unlock every ticket.
        let mut differ = 0;
        for k in 0..4u64 {
            let mut b = Board::new();
            let mut human = Vec::new();
            while b.winner().is_none() && human.len() < 12 {
                let h = choose_move(&b, Difficulty::Veteran, 99 + k).unwrap();
                b.play(h).unwrap();
                human.push(h);
                if b.winner().is_some() {
                    break;
                }
                b.apply_ai(choose_move(&b, Difficulty::Hell, 1000 + k).unwrap());
            }
            let a = replay(1000 + k, Difficulty::Hell, &human);
            let other = replay(5000 + k, Difficulty::Hell, &human);
            match (a, other) {
                (Ok(x), Ok(y)) if x.ai_moves == y.ai_moves => {}
                _ => differ += 1,
            }
        }
        assert!(differ >= 3, "only {differ}/4 transcripts diverged under a new seed");
    }
}
