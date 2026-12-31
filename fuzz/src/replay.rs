//! A short smoke run on stable (`cargo test --lib`): the seeds in `seeds/<target>/`, then changed copies of them from
//! a fixed-seed generator.

use std::path::Path;

/// Changed copies of the seeds of `panel-bytes`.
const CHANGED_BYTES: usize = 4000;

/// Changed copies of the seeds of `panel-text`: fewer, as the parser takes some 10 ms for one in a debug build.
const CHANGED_TEXTS: usize = 500;

/// xorshift64*: the same numbers on every run.
fn numbers() -> impl FnMut() -> usize {
    let mut state: u64 = 0x9E37_79B9_7F4A_7C15;
    move || {
        state ^= state >> 12;
        state ^= state << 25;
        state ^= state >> 27;
        (state.wrapping_mul(0x2545_F491_4F6C_DD1D) >> 32) as usize
    }
}

fn seeds(target: &str) -> Vec<Vec<u8>> {
    let dir = Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("seeds")
        .join(target);
    let mut files: Vec<_> = std::fs::read_dir(&dir)
        .unwrap_or_else(|e| panic!("{}: {e}", dir.display()))
        .map(|e| e.unwrap().path())
        .collect();
    files.sort();
    assert!(!files.is_empty(), "{} has no seeds", dir.display());
    files.iter().map(|f| std::fs::read(f).unwrap()).collect()
}

/// Runs `target` over its seeds and copies of them with a few places changed. Returns how many it took, and how many
/// it refused.
fn run(target: &str, copies: usize, body: impl Fn(&[u8]) -> bool) -> (usize, usize) {
    let seeds = seeds(target);
    let mut next = numbers();
    let changed = (0..copies).map(|n| {
        let mut input = seeds[n % seeds.len()].clone();
        for _ in 0..=next() % 3 {
            let (at, from) = (next() % input.len(), next() % input.len());
            match next() % 4 {
                0 => input[at] = next() as u8,
                1 => input[at] = input[from],
                2 => input.truncate(at.max(1)),
                _ => {
                    // a piece of the seed at another place: words where they do not belong
                    let piece = input[from..(from + next() % 40).min(input.len())].to_vec();
                    input.splice(at..at, piece);
                }
            }
        }
        input
    });
    let all = seeds.iter().cloned().chain(changed);
    let (taken, refused): (Vec<_>, Vec<_>) =
        all.map(|input| body(&input)).partition(|taken| *taken);
    (taken.len(), refused.len())
}

#[test]
fn panel_bytes() {
    let (taken, refused) = run("panel-bytes", CHANGED_BYTES, crate::walks::all_of_it);
    assert!(taken > 0 && refused > 0, "{taken} taken, {refused} refused");
}

#[test]
fn panel_text() {
    let (taken, refused) = run("panel-text", CHANGED_TEXTS, crate::text::read_and_write);
    assert!(taken > 0 && refused > 0, "{taken} taken, {refused} refused");
}
