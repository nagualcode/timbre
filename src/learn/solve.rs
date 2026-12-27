//! Least squares, the old way.

/// Solves `A x = b` for a symmetric, positive `A` (row by row, `n` × `n`) and
/// as many right hand sides as `b` has columns. `A` is used up.
pub fn solve(a: &mut [f64], b: &mut [f64], n: usize) {
    let m = b.len() / n;
    for j in 0..n {
        for i in j..n {
            let mut s = a[i * n + j];
            for k in 0..j {
                s -= a[i * n + k] * a[j * n + k];
            }
            a[i * n + j] = if i == j { s.max(1e-12).sqrt() } else { s / a[j * n + j] };
        }
    }
    for c in 0..m {
        for i in 0..n {
            let mut s = b[i * m + c];
            for k in 0..i {
                s -= a[i * n + k] * b[k * m + c];
            }
            b[i * m + c] = s / a[i * n + i];
        }
        for i in (0..n).rev() {
            let mut s = b[i * m + c];
            for k in i + 1..n {
                s -= a[k * n + i] * b[k * m + c];
            }
            b[i * m + c] = s / a[i * n + i];
        }
    }
}

#[cfg(test)]
mod tests {
    #[test]
    fn two_by_two() {
        let (mut a, mut b) = (vec![4.0, 1.0, 1.0, 3.0], vec![1.0, 2.0]);
        super::solve(&mut a, &mut b, 2);
        assert!((b[0] - 1.0 / 11.0).abs() < 1e-12 && (b[1] - 7.0 / 11.0).abs() < 1e-12);
    }
}
