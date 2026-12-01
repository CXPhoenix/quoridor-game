//! Shared Quoridor engine: rules, deterministic AI and transcript replay.
//!
//! The browser runs this crate as WASM to play; the verifier server runs the
//! same code natively to replay a submitted transcript, so the two always
//! agree on every AI move.

pub mod ai;
pub mod board;
pub mod commit;
pub mod notation;
pub mod replay;
pub mod search;

pub use ai::{choose_move, Difficulty};
pub use commit::{commitment, SALT_LEN};
pub use board::{Board, Cell, Move, MoveError, Orientation};
pub use notation::{format_move, parse_move};
pub use replay::{replay, Outcome, ReplayError, MAX_PLIES};
