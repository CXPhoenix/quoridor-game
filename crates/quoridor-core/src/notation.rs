//! Text notation for moves, used in transcripts sent to the verifier.
//!
//! Columns are letters `a`..`i` (left to right). Pawn rows are numbered from
//! the human's side: row 1 is the bottom (internal row 8), row 9 the top.
//! A pawn move is a cell such as `e2`. A wall is its anchor plus `h` or `v`,
//! with anchor rows numbered 1..8 the same way: `e3h` is a horizontal wall
//! whose anchor is the gap between pawn rows 3 and 4, spanning columns e-f.

use crate::board::{Cell, Move, Orientation, ANCHORS, SIZE};

pub fn format_move(m: Move) -> String {
    match m {
        Move::Pawn(c) => format!("{}{}", (b'a' + c.col) as char, SIZE - c.row),
        Move::Wall { row, col, orientation } => format!(
            "{}{}{}",
            (b'a' + col) as char,
            ANCHORS - row,
            match orientation {
                Orientation::Horizontal => 'h',
                Orientation::Vertical => 'v',
            }
        ),
    }
}

pub fn parse_move(s: &str) -> Option<Move> {
    let b = s.as_bytes();
    if !(2..=3).contains(&b.len()) {
        return None;
    }
    let col = b[0].checked_sub(b'a')?;
    let num = b[1].checked_sub(b'0')?;
    match b.get(2) {
        None => {
            if col >= SIZE || !(1..=SIZE).contains(&num) {
                return None;
            }
            Some(Move::Pawn(Cell::new(SIZE - num, col)))
        }
        Some(&o) => {
            if col >= ANCHORS || !(1..=ANCHORS).contains(&num) {
                return None;
            }
            let orientation = match o {
                b'h' => Orientation::Horizontal,
                b'v' => Orientation::Vertical,
                _ => return None,
            };
            Some(Move::Wall { row: ANCHORS - num, col, orientation })
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn round_trips_every_cell_and_wall() {
        for row in 0..SIZE {
            for col in 0..SIZE {
                let m = Move::Pawn(Cell::new(row, col));
                assert_eq!(parse_move(&format_move(m)), Some(m));
            }
        }
        for row in 0..ANCHORS {
            for col in 0..ANCHORS {
                for orientation in [Orientation::Horizontal, Orientation::Vertical] {
                    let m = Move::Wall { row, col, orientation };
                    assert_eq!(parse_move(&format_move(m)), Some(m));
                }
            }
        }
    }

    #[test]
    fn known_squares() {
        assert_eq!(format_move(Move::Pawn(Cell::new(8, 4))), "e1");
        assert_eq!(format_move(Move::Pawn(Cell::new(0, 4))), "e9");
    }

    #[test]
    fn rejects_garbage() {
        for s in ["", "e", "j1", "e0", "e10", "i9h", "a9v", "e3x", "E3"] {
            assert_eq!(parse_move(s), None, "{s}");
        }
    }
}
