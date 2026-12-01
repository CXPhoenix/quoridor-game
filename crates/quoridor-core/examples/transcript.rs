//! Emits JSON lines `{"seed","difficulty","human":[...],"ai":[...]}` for
//! self-play games (human side played by the veteran AI). Used to check that
//! the WASM build picks exactly the same AI moves as the native verifier.
//! `cargo run --release -p quoridor-core --example transcript -- <games> <difficulty>`
use quoridor_core::{choose_move, format_move, replay, Board, Difficulty};

fn main() {
    let a: Vec<String> = std::env::args().collect();
    let games: u64 = a[1].parse().unwrap();
    let d = Difficulty::parse(&a[2]).unwrap();
    for g in 0..games {
        let seed = 0x9E37_79B9_7F4A_7C15u64.wrapping_mul(g + 1);
        let mut b = Board::new();
        let mut human = Vec::new();
        while b.winner().is_none() && b.ply() < 200 {
            let Some(h) = choose_move(&b, Difficulty::Veteran, seed ^ 0xABCD) else { break };
            b.play(h).unwrap();
            human.push(h);
            if b.winner().is_some() { break; }
            let Some(r) = choose_move(&b, d, seed) else { break };
            b.apply_ai(r);
        }
        let r = replay(seed, d, &human).unwrap();
        let q = |v: Vec<String>| v.iter().map(|s| format!("\"{s}\"")).collect::<Vec<_>>().join(",");
        println!(
            "{{\"seed\":\"{seed:016x}\",\"difficulty\":\"{}\",\"human\":[{}],\"ai\":[{}]}}",
            d.as_str(),
            q(human.iter().map(|&m| format_move(m)).collect()),
            q(r.ai_moves.iter().map(|&m| format_move(m)).collect())
        );
    }
}
