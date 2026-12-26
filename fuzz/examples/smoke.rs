//! A short run on stable Rust: every seed, then simple random changes of them.
//! It has no coverage feedback, so it finds only the cheap faults.
//! `cargo run --release --example smoke -- SEEDS [SECONDS] [TARGET...]`

use std::panic::{catch_unwind, AssertUnwindSafe};
use std::time::Instant;

type Body = fn(&[u8]);

const TARGETS: [(&str, Body); 7] = [
    ("text", tegas_fuzz::text),
    ("sealed", tegas_fuzz::sealed),
    ("sealed_entries", tegas_fuzz::sealed_entries),
    ("final_pdf", tegas_fuzz::final_pdf),
    ("office", tegas_fuzz::office),
    ("office_entries", tegas_fuzz::office_entries),
    ("lists", tegas_fuzz::lists),
];

/// xorshift64: the same run every time.
struct Random(u64);

impl Random {
    fn below(&mut self, n: usize) -> usize {
        self.0 ^= self.0 << 13;
        self.0 ^= self.0 >> 7;
        self.0 ^= self.0 << 17;
        (self.0 % n.max(1) as u64) as usize
    }
}

fn mutate(random: &mut Random, seeds: &[Vec<u8>]) -> Vec<u8> {
    let mut data = seeds[random.below(seeds.len())].clone();
    for _ in 0..=random.below(4) {
        let at = random.below(data.len() + 1);
        let end = (at + random.below(16)).min(data.len());
        match random.below(5) {
            0 if at < data.len() => data[at] ^= 1 << random.below(8),
            1 => drop(data.drain(at..end)),
            2 => data.truncate(at),
            3 => {
                let other = &seeds[random.below(seeds.len())];
                let from = random.below(other.len() + 1);
                let to = (from + random.below(64)).min(other.len());
                data.splice(at..end, other[from..to].iter().copied());
            }
            _ => {
                let words: [&[u8]; 8] = [b"0", b"-1", b"\"", b"{}", b"<", b"|", b"\n", b"\xff\xff"];
                let word = words[random.below(words.len())];
                data.splice(at..end, word.iter().copied());
            }
        }
    }
    data
}

fn main() {
    let mut args = std::env::args().skip(1);
    let folder = args.next().expect("the folder of the seeds");
    let seconds: u64 = args.next().map_or(30, |s| s.parse().expect("seconds"));
    let only: Vec<String> = args.collect();
    let mut failed = false;
    for (name, body) in TARGETS {
        if !only.is_empty() && !only.iter().any(|o| o == name) {
            continue;
        }
        let mut paths: Vec<_> = std::fs::read_dir(format!("{folder}/{name}"))
            .expect("seeds")
            .map(|e| e.expect("seed").path())
            .collect();
        paths.sort();
        let seeds: Vec<Vec<u8>> = paths
            .iter()
            .map(|p| std::fs::read(p).expect("seed"))
            .collect();
        let mut random = Random(0x9E37_79B9_7F4A_7C15);
        let start = Instant::now();
        let mut runs = 0;
        let mut slowest = 0;
        loop {
            let data = match seeds.get(runs) {
                Some(seed) => seed.clone(),
                None if start.elapsed().as_secs() < seconds => mutate(&mut random, &seeds),
                None => break,
            };
            let one = Instant::now();
            if catch_unwind(AssertUnwindSafe(|| body(&data))).is_err() {
                let path = format!("{folder}/crash-{name}");
                std::fs::write(&path, &data).expect("write");
                println!("{name}: FAILED after {runs} runs, input in {path}");
                failed = true;
                break;
            }
            slowest = slowest.max(one.elapsed().as_millis());
            runs += 1;
        }
        println!(
            "{name}: {runs} runs, {} seeds, slowest {slowest} ms",
            seeds.len()
        );
    }
    std::process::exit(i32::from(failed));
}
