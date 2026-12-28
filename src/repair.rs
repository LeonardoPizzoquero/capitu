//! Error correction: an irregular repeat-accumulate code over the whole page.
//!
//! The first third of the message bits takes part in 12 checks each, the rest in 3. Each check bit also carries the one before it.
//! Reading works on how sure each cell is, not on plain zeros and ones.
use crate::random::Random;

const STRONG: usize = 12;
const PLAIN: usize = 3;
const ROUNDS: usize = 200;
/// Gives up after this many rounds without progress.
const PATIENCE: usize = 12;

/// For each edge, grouped by message bit, the check it belongs to.
fn graph(message: usize, checks: usize) -> Vec<u32> {
    let strong = message / 3;
    let edges = strong * STRONG + (message - strong) * PLAIN;
    let mut check: Vec<u32> = (0..edges).map(|e| (e % checks) as u32).collect();
    let mut random = Random::new(0x5EED_C0DE ^ ((message as u64) << 32) ^ checks as u64);
    random.shuffle(&mut check);
    // A bit must not take part twice in the same check.
    let span = |bit: usize| {
        if bit < strong { (bit * STRONG, STRONG) } else { (strong * STRONG + (bit - strong) * PLAIN, PLAIN) }
    };
    for _ in 0..8 {
        let mut clean = true;
        for bit in 0..message {
            let (start, degree) = span(bit);
            for a in start + 1..start + degree {
                if check[start..a].contains(&check[a]) {
                    check.swap(a, random.below(edges));
                    clean = false;
                }
            }
        }
        if clean {
            break;
        }
    }
    check
}

fn degree(bit: usize, message: usize) -> usize {
    if bit < message / 3 { STRONG } else { PLAIN }
}

/// The check bits of a message.
pub fn protect(message: &[bool], checks: usize) -> Vec<bool> {
    let graph = graph(message.len(), checks);
    let mut out = vec![false; checks];
    let mut edge = 0;
    for (bit, &value) in message.iter().enumerate() {
        for _ in 0..degree(bit, message.len()) {
            out[graph[edge] as usize] ^= value;
            edge += 1;
        }
    }
    for i in 1..checks {
        out[i] ^= out[i - 1];
    }
    out
}

/// Finds the message from how sure each bit is: above zero means one. `None` if it cannot.
pub fn repair(sure: &[f32], message: usize) -> Option<Vec<bool>> {
    let checks = sure.len() - message;
    let graph = graph(message, checks);
    // Edges grouped by check: message bits first, then the check bit and the one before it.
    let mut start = vec![0u32; checks + 1];
    for &c in &graph {
        start[c as usize + 1] += 1;
    }
    for c in 0..checks {
        start[c + 1] += start[c] + if c == 0 { 1 } else { 2 };
    }
    let mut fill: Vec<u32> = start[..checks].to_vec();
    let mut bits = vec![0u32; start[checks] as usize];
    let mut edge = 0;
    for bit in 0..message {
        for _ in 0..degree(bit, message) {
            let c = graph[edge] as usize;
            bits[fill[c] as usize] = bit as u32;
            fill[c] += 1;
            edge += 1;
        }
    }
    for c in 0..checks {
        bits[fill[c] as usize] = (message + c) as u32;
        if c > 0 {
            bits[fill[c] as usize + 1] = (message + c - 1) as u32;
        }
    }
    drop(graph);
    // Above zero means zero from here on, as is usual.
    let mut total: Vec<f32> = sure.iter().map(|s| -s.clamp(-30.0, 30.0)).collect();
    let mut told = vec![0f32; bits.len()];
    let mut heard: Vec<f32> = Vec::new();
    let mut before: Vec<f32> = Vec::new();
    let (mut fewest, mut since) = (usize::MAX, 0);
    for _ in 0..ROUNDS {
        let mut wrong = 0usize;
        for c in 0..checks {
            let range = start[c] as usize..start[c + 1] as usize;
            let (bits, told) = (&bits[range.clone()], &mut told[range]);
            heard.clear();
            before.clear();
            let (mut product, mut parity) = (1f32, false);
            for (&bit, &t) in bits.iter().zip(told.iter()) {
                let all = total[bit as usize];
                parity ^= all < 0.0;
                let rest = all - t;
                before.push(product);
                let soft = (rest * 0.5).clamp(-9.0, 9.0).tanh();
                heard.push(soft);
                product *= soft;
            }
            wrong += usize::from(parity);
            let mut after = 1f32;
            for k in (0..bits.len()).rev() {
                let new = 2.0 * (before[k] * after).clamp(-0.999_999, 0.999_999).atanh();
                after *= heard[k];
                total[bits[k] as usize] += new - told[k];
                told[k] = new;
            }
        }
        if wrong == 0 {
            return Some(total[..message].iter().map(|&t| t < 0.0).collect());
        }
        since += 1;
        if wrong < fewest - fewest / 200 {
            (fewest, since) = (wrong, 0);
        }
        if since == PATIENCE {
            return None;
        }
    }
    None
}

#[cfg(test)]
mod tests {
    use super::*;

    fn noisy(rate: f64, noise: f64) -> bool {
        let (total, mut random) = (60_000, Random::new(3));
        let size = (total as f64 * rate) as usize;
        let message: Vec<bool> = (0..size).map(|_| random.bit()).collect();
        let checks = protect(&message, total - size);
        let mut uniform = || (random.next() >> 11) as f64 / (1u64 << 53) as f64;
        let sure: Vec<f32> = message
            .iter()
            .chain(&checks)
            .map(|&bit| {
                let normal = (-2.0 * (1.0 - uniform()).ln()).sqrt() * (std::f64::consts::TAU * uniform()).cos();
                let value = if bit { 1.0 } else { -1.0 } + noise * normal;
                (2.0 * value / (noise * noise)) as f32
            })
            .collect();
        repair(&sure, size).is_some_and(|found| found == message)
    }

    #[test]
    fn repairs_a_page_with_one_cell_in_twelve_wrong() {
        assert!(noisy(0.6, 0.72));
        assert!(noisy(0.8, 0.5));
    }

    #[test]
    fn gives_up_on_too_much_noise() {
        assert!(!noisy(0.6, 1.1));
    }
}
