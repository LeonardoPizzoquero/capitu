//! Small systems of equations.

/// Solves `matrix * x = right` for a symmetric positive matrix, by rows. `right` may have several columns.
pub fn solve(mut matrix: Vec<f64>, mut right: Vec<Vec<f64>>) -> Vec<Vec<f64>> {
    let n = right[0].len();
    // Cholesky.
    for j in 0..n {
        for k in 0..j {
            let pivot = matrix[j * n + k];
            for i in j..n {
                matrix[i * n + j] -= matrix[i * n + k] * pivot;
            }
        }
        let root = matrix[j * n + j].max(1e-12).sqrt();
        for i in j..n {
            matrix[i * n + j] /= root;
        }
    }
    for x in &mut right {
        for i in 0..n {
            let known: f64 = (0..i).map(|k| matrix[i * n + k] * x[k]).sum();
            x[i] = (x[i] - known) / matrix[i * n + i];
        }
        for i in (0..n).rev() {
            let known: f64 = (i + 1..n).map(|k| matrix[k * n + i] * x[k]).sum();
            x[i] = (x[i] - known) / matrix[i * n + i];
        }
    }
    right
}

/// Least squares: rows of inputs, their weights and two outputs each, with a pull towards zero on all inputs but the first.
pub fn fit(rows: &[Vec<f64>], weights: &[f64], outputs: &[(f64, f64)], pull: f64) -> [Vec<f64>; 2] {
    let n = rows[0].len();
    let mut matrix = vec![0.0; n * n];
    let mut right = vec![vec![0.0; n]; 2];
    for ((row, &w), &(x, y)) in rows.iter().zip(weights).zip(outputs) {
        for i in 0..n {
            for j in 0..=i {
                matrix[i * n + j] += w * row[i] * row[j];
            }
            right[0][i] += w * row[i] * x;
            right[1][i] += w * row[i] * y;
        }
    }
    for i in 0..n {
        matrix[i * n + i] += if i == 0 { 1e-9 } else { pull };
    }
    let mut out = solve(matrix, right).into_iter();
    [out.next().unwrap_or_default(), out.next().unwrap_or_default()]
}

/// The perspective that takes four places to four others, as nine numbers.
pub fn perspective(from: [(f64, f64); 4], to: [(f64, f64); 4]) -> [f64; 9] {
    let mut m = [[0f64; 9]; 8];
    for (k, (&(x, y), &(u, v))) in from.iter().zip(&to).enumerate() {
        m[2 * k] = [x, y, 1.0, 0.0, 0.0, 0.0, -u * x, -u * y, u];
        m[2 * k + 1] = [0.0, 0.0, 0.0, x, y, 1.0, -v * x, -v * y, v];
    }
    for c in 0..8 {
        let best = (c..8).max_by(|&a, &b| m[a][c].abs().total_cmp(&m[b][c].abs())).unwrap_or(c);
        m.swap(c, best);
        let row = m[c];
        for (i, other) in m.iter_mut().enumerate() {
            if i != c && row[c] != 0.0 {
                let times = other[c] / row[c];
                for (o, r) in other.iter_mut().zip(&row) {
                    *o -= times * r;
                }
            }
        }
    }
    let mut out = [1.0; 9];
    for c in 0..8 {
        out[c] = if m[c][c] == 0.0 { 0.0 } else { m[c][8] / m[c][c] };
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn perspective_hits_its_corners() {
        let from = [(15.0, 15.0), (1857.0, 15.0), (1857.0, 993.0), (15.0, 993.0)];
        let to = [(486.0, 180.0), (3254.0, 210.0), (3230.0, 1670.0), (480.0, 1660.0)];
        let h = perspective(from, to);
        for ((x, y), (u, v)) in from.into_iter().zip(to) {
            let w = h[6] * x + h[7] * y + h[8];
            assert!(((h[0] * x + h[1] * y + h[2]) / w - u).abs() < 1e-6);
            assert!(((h[3] * x + h[4] * y + h[5]) / w - v).abs() < 1e-6);
        }
    }

    #[test]
    fn fit_finds_a_line() {
        let rows: Vec<Vec<f64>> = (0..9).map(|k| vec![1.0, f64::from(k)]).collect();
        let outputs: Vec<(f64, f64)> = (0..9).map(|k| (2.0 + 3.0 * f64::from(k), 1.0 - f64::from(k))).collect();
        let [a, b] = fit(&rows, &[1.0; 9], &outputs, 0.0);
        assert!((a[0] - 2.0).abs() < 1e-6 && (a[1] - 3.0).abs() < 1e-6 && (b[1] + 1.0).abs() < 1e-6);
    }
}
