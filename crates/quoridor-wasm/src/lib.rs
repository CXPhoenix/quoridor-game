//! Browser bindings. The page keeps a `Game` and talks to it in move notation
//! (see `quoridor_core::notation`), so the UI never re-implements the rules.

use quoridor_core::commit::{from_hex, to_hex};
use quoridor_core::{board::ANCHORS, commitment, SALT_LEN, choose_move, format_move, parse_move, Board, Difficulty, Orientation};
use wasm_bindgen::prelude::*;

#[wasm_bindgen]
pub struct Game {
    board: Board,
    difficulty: Difficulty,
    seed: u64,
    human_moves: Vec<String>,
}

#[wasm_bindgen]
impl Game {
    /// `seed_hex` is the 16-hex-digit seed issued by the server.
    #[wasm_bindgen(constructor)]
    pub fn new(difficulty: &str, seed_hex: &str) -> Result<Game, JsError> {
        let difficulty = Difficulty::parse(difficulty).ok_or_else(|| JsError::new("unknown difficulty"))?;
        let seed = u64::from_str_radix(seed_hex, 16).map_err(|_| JsError::new("bad seed"))?;
        Ok(Game { board: Board::new(), difficulty, seed, human_moves: Vec::new() })
    }

    /// Plays a human move; returns an error message when illegal.
    pub fn play_human(&mut self, notation: &str) -> Result<(), JsError> {
        if self.board.to_move() != 0 {
            return Err(JsError::new("not your turn"));
        }
        let m = parse_move(notation).ok_or_else(|| JsError::new("bad notation"))?;
        self.board.play(m).map_err(|e| JsError::new(&format!("{e:?}")))?;
        self.human_moves.push(format_move(m));
        Ok(())
    }

    /// Computes and plays the AI reply; returns its notation, or `undefined`
    /// when the AI has nothing to play.
    pub fn play_ai(&mut self) -> Option<String> {
        if self.board.to_move() != 1 {
            return None;
        }
        let m = choose_move(&self.board, self.difficulty, self.seed)?;
        self.board.apply_ai(m);
        Some(format_move(m))
    }

    /// 0 = human, 1 = AI, -1 = nobody yet.
    pub fn winner(&self) -> i32 {
        self.board.winner().map_or(-1, |w| w as i32)
    }
    pub fn ply(&self) -> u32 {
        self.board.ply()
    }

    /// JSON snapshot for rendering:
    /// `{pawns:[[r,c],[r,c]], walls_left:[n,n], h:[[r,c]...], v:[[r,c]...], to_move, legal_pawn:["e2",...]}`
    pub fn state_json(&self) -> String {
        let b = &self.board;
        let mut h = Vec::new();
        let mut v = Vec::new();
        for r in 0..ANCHORS {
            for c in 0..ANCHORS {
                if b.has_wall(r, c, Orientation::Horizontal) {
                    h.push(format!("[{r},{c}]"));
                }
                if b.has_wall(r, c, Orientation::Vertical) {
                    v.push(format!("[{r},{c}]"));
                }
            }
        }
        let legal: Vec<String> = if b.winner().is_none() && b.to_move() == 0 {
            b.pawn_moves().into_iter().map(|c| format!("\"{}\"", format_move(quoridor_core::Move::Pawn(c)))).collect()
        } else {
            Vec::new()
        };
        let (p0, p1) = (b.pawn(0), b.pawn(1));
        format!(
            "{{\"pawns\":[[{},{}],[{},{}]],\"walls_left\":[{},{}],\"h\":[{}],\"v\":[{}],\"to_move\":{},\"legal_pawn\":[{}]}}",
            p0.row, p0.col, p1.row, p1.col,
            b.walls_left(0), b.walls_left(1),
            h.join(","), v.join(","),
            b.to_move(),
            legal.join(",")
        )
    }

    /// Whether a wall in notation (e.g. `e3h`) is legal for the human now.
    pub fn wall_ok(&self, notation: &str) -> bool {
        self.board.to_move() == 0 && parse_move(notation).is_some_and(|m| self.board.is_legal(m).is_ok())
    }

    /// Commitment to this game's human moves (64 hex chars), for
    /// `POST /api/commit`. `salt_hex` is 32 random bytes as hex; keep it for
    /// the reveal.
    pub fn commitment_hex(&self, ticket: &str, salt_hex: &str) -> Result<String, JsError> {
        let salt = from_hex::<SALT_LEN>(salt_hex).ok_or_else(|| JsError::new("salt must be 64 hex chars"))?;
        Ok(to_hex(&commitment(ticket, &salt, &self.human_moves)))
    }

    /// The human's moves so far, as a JSON array of notation strings.
    pub fn transcript_json(&self) -> String {
        let quoted: Vec<String> = self.human_moves.iter().map(|m| format!("\"{m}\"")).collect();
        format!("[{}]", quoted.join(","))
    }
}
