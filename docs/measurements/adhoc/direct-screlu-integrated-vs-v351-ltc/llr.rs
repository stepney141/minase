//! Compute the diagnostic likelihood ratio with the same implementation as the match runner.
#[allow(dead_code)]
mod stats;

fn main() {
    let bins: [u64; 5] = std::env::args()
        .skip(1)
        .map(|x| x.parse().unwrap())
        .collect::<Vec<_>>()
        .try_into()
        .unwrap();
    println!("{:.10}", stats::gsprt_llr(&bins));
}
