//! Small dense linear systems, also singular ones: of all solutions the smallest is returned.

/// Solve `a x = b` (row-major, n by n). Returns the solution and whether it was unique.
pub fn solve(a: &[f64], b: &[f64]) -> (Vec<f64>, bool) {
    let n = b.len();
    if n == 0 {
        return (Vec::new(), true);
    }
    // Scaling rows and columns alike keeps forces and torques comparable.
    let d: Vec<f64> = (0..n)
        .map(|i| {
            let m = (0..n).map(|j| a[i * n + j].abs().max(a[j * n + i].abs())).fold(0.0, f64::max);
            if m > 0.0 { 1.0 / m.sqrt() } else { 1.0 }
        })
        .collect();
    let m: Vec<f64> = (0..n * n).map(|k| a[k] * d[k / n] * d[k % n]).collect();
    let r: Vec<f64> = (0..n).map(|i| b[i] * d[i]).collect();
    let (y, unique) = match eliminate(&m, &r) {
        Some(y) => (y, true),
        None => (smallest(&m, &r), false),
    };
    (y.iter().zip(&d).map(|(y, d)| y * d).collect(), unique)
}

/// Gaussian elimination with full pivoting; None if the matrix is singular to working accuracy.
fn eliminate(a: &[f64], b: &[f64]) -> Option<Vec<f64>> {
    let n = b.len();
    let (mut m, mut r) = (a.to_vec(), b.to_vec());
    let mut order: Vec<usize> = (0..n).collect();
    let largest = a.iter().fold(0.0f64, |s, x| s.max(x.abs()));
    for k in 0..n {
        let (mut p, mut c, mut best) = (k, k, 0.0);
        for i in k..n {
            for j in k..n {
                if m[i * n + j].abs() > best {
                    (p, c, best) = (i, j, m[i * n + j].abs());
                }
            }
        }
        if best <= 1e-11 * largest {
            return None;
        }
        if p != k {
            for j in 0..n {
                m.swap(p * n + j, k * n + j);
            }
            r.swap(p, k);
        }
        if c != k {
            for i in 0..n {
                m.swap(i * n + c, i * n + k);
            }
            order.swap(c, k);
        }
        for i in k + 1..n {
            let f = m[i * n + k] / m[k * n + k];
            if f != 0.0 {
                for j in k..n {
                    m[i * n + j] -= f * m[k * n + j];
                }
                r[i] -= f * r[k];
            }
        }
    }
    let mut x = vec![0.0; n];
    for k in (0..n).rev() {
        let s: f64 = (k + 1..n).map(|j| m[k * n + j] * r[j]).sum();
        r[k] = (r[k] - s) / m[k * n + k];
        x[order[k]] = r[k];
    }
    Some(x)
}

/// Least-squares solution of least size, by one-sided Jacobi rotations (singular values).
fn smallest(a: &[f64], b: &[f64]) -> Vec<f64> {
    let n = b.len();
    // Columns of u become orthogonal; w collects the rotations.
    let mut u: Vec<Vec<f64>> = (0..n).map(|j| (0..n).map(|i| a[i * n + j]).collect()).collect();
    let mut w: Vec<Vec<f64>> = (0..n).map(|j| (0..n).map(|i| f64::from(i == j)).collect()).collect();
    let dot = |x: &[f64], y: &[f64]| x.iter().zip(y).map(|(a, b)| a * b).sum::<f64>();
    // Columns this small are rounding and point anywhere.
    let noise = u.iter().map(|c| dot(c, c)).fold(0.0, f64::max) * 1e-28;
    for _ in 0..60 {
        let mut off = 0.0f64;
        for i in 0..n {
            for j in i + 1..n {
                let (p, q, r) = (dot(&u[i], &u[i]), dot(&u[j], &u[j]), dot(&u[i], &u[j]));
                if p.min(q) <= noise || r.abs() <= 1e-15 * (p * q).sqrt() {
                    continue;
                }
                off = off.max(r.abs() / (p * q).sqrt());
                let z = (q - p) / (2.0 * r);
                let t = z.signum() / (z.abs() + (1.0 + z * z).sqrt());
                let c = 1.0 / (1.0 + t * t).sqrt();
                for set in [&mut u, &mut w] {
                    let (left, right) = set.split_at_mut(j);
                    for (x, y) in left[i].iter_mut().zip(&mut right[0]) {
                        (*x, *y) = (c * (*x - t * *y), c * (*y + t * *x));
                    }
                }
            }
        }
        if off < 1e-14 {
            break;
        }
    }
    let size: Vec<f64> = u.iter().map(|c| dot(c, c)).collect();
    let cut = size.iter().copied().fold(0.0, f64::max) * 1e-20;
    let mut x = vec![0.0; n];
    for j in 0..n {
        if size[j] > cut {
            let f = dot(&u[j], b) / size[j];
            for i in 0..n {
                x[i] += f * w[j][i];
            }
        }
    }
    x
}

#[cfg(test)]
mod tests {
    use super::solve;

    #[test]
    fn regular_and_singular() {
        let (x, unique) = solve(&[2.0, 1.0, 1.0, 0.0, 3.0, 1.0, 1.0, 0.0, 0.0], &[7.0, 9.0, 1.0]);
        assert!(unique && (x[0] - 1.0).abs() < 1e-14 && (x[1] - 2.0).abs() < 1e-14 && (x[2] - 3.0).abs() < 1e-14);
        // Two equal supports share a load evenly.
        let (x, unique) = solve(&[1.0, 1.0, 1.0, 1.0], &[10.0, 10.0]);
        assert!(!unique && (x[0] - 5.0).abs() < 1e-12 && (x[1] - 5.0).abs() < 1e-12);
        assert_eq!(solve(&[0.0], &[0.0]).0, [0.0]);
    }
}
