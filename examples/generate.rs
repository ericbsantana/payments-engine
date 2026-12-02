use std::env;
use std::io::{self, BufWriter, Write};

const CLIENTS: u32 = 10_000;

fn main() -> io::Result<()> {
    let rows: u32 = env::args()
        .nth(1)
        .and_then(|n| n.parse().ok())
        .unwrap_or(1_000_000);
    let mut state: u64 = 1;
    let mut out = BufWriter::new(io::stdout().lock());
    writeln!(out, "type,client,tx,amount")?;
    for tx in 1..=rows {
        // Knuth MMIX LCG constants
        state = state
            .wrapping_mul(6364136223846793005)
            .wrapping_add(1442695040888963407);
        let roll = (state >> 33) % 100;
        let earlier = 1 + (state >> 8) as u32 % tx;
        let amount = format!("{}.{:04}", (state >> 20) % 1000, (state >> 40) % 10_000);
        match roll {
            0..60 => writeln!(out, "deposit,{},{tx},{amount}", tx % CLIENTS)?,
            60..90 => writeln!(out, "withdrawal,{},{tx},{amount}", tx % CLIENTS)?,
            90..95 => writeln!(out, "dispute,{},{earlier},", earlier % CLIENTS)?,
            95..98 => writeln!(out, "resolve,{},{earlier},", earlier % CLIENTS)?,
            _ => writeln!(out, "chargeback,{},{earlier},", earlier % CLIENTS)?,
        }
    }
    out.flush()
}
