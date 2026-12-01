//! AI-vs-AI arena: `cargo run --release -p quoridor-core --example arena -- <p0> <p1> <games>`
use quoridor_core::{choose_move, Board, Difficulty, MAX_PLIES};
use std::time::Instant;

fn main() {
    let a: Vec<String> = std::env::args().collect();
    let p = [Difficulty::parse(&a[1]).unwrap(), Difficulty::parse(&a[2]).unwrap()];
    let games: u64 = a[3].parse().unwrap();
    let (mut wins, mut worst, mut total, mut n) = ([0u32; 3], [0u128; 2], [0u128; 2], [0u128; 2]);
    for g in 0..games {
        let mut b = Board::new();
        while b.winner().is_none() && b.ply() < MAX_PLIES {
            let who = b.to_move() as usize;
            let t = Instant::now();
            let m = choose_move(&b, p[who], 1000 + g * 7919 + who as u64);
            let el = t.elapsed().as_micros();
            worst[who] = worst[who].max(el);
            total[who] += el;
            n[who] += 1;
            match m { Some(m) => b.apply_ai(m), None => break }
        }
        wins[b.winner().map_or(2, |w| w as usize)] += 1;
    }
    println!("{:?} vs {:?}: p0 {} / p1 {} / draw {}", p[0], p[1], wins[0], wins[1], wins[2]);
    for i in 0..2 { println!("  p{i} avg {} ms, worst {} ms", total[i] / n[i].max(1) / 1000, worst[i] / 1000); }
}
