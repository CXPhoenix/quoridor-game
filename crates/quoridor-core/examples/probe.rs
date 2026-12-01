//! Prints search depth reached per move in a self-play game: `--example probe -- <budget>`
use quoridor_core::search::{search, Limits};
use quoridor_core::Board;
fn main() {
    let budget: u64 = std::env::args().nth(1).unwrap().parse().unwrap();
    let mut b = Board::new();
    while b.winner().is_none() && b.ply() < 60 {
        let t = std::time::Instant::now();
        let i = search(&b, Limits { node_budget: budget, ..quoridor_core::ai::HELL_LIMITS }, 1);
        println!("ply {:>2} depth {:>2} nodes {:>7} score {:>7} {:?} {} ms", b.ply(), i.depth, i.nodes, i.score, i.best.unwrap(), t.elapsed().as_millis());
        b.apply_ai(i.best.unwrap());
    }
}
