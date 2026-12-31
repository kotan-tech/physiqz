//! Special functions used by exact solutions.

use std::f64::consts::FRAC_PI_2;

/// Complete elliptic integral of the first kind K(k), modulus k, by the AGM.
pub fn ellip_k(k: f64) -> f64 {
    let (mut a, mut b) = (1.0, (1.0 - k * k).sqrt());
    while (a - b).abs() > 1e-15 * a {
        (a, b) = ((a + b) / 2.0, (a * b).sqrt());
    }
    FRAC_PI_2 / a
}

/// Jacobi elliptic functions (sn, cn, dn) of argument u and modulus k, 0 <= k < 1.
pub fn jacobi(u: f64, k: f64) -> (f64, f64, f64) {
    // Descending Landen / AGM scheme, Abramowitz & Stegun 16.4.
    let mut a = vec![1.0];
    let mut c = vec![k];
    let mut b = (1.0 - k * k).sqrt();
    while c[c.len() - 1].abs() > 1e-16 && a.len() < 32 {
        let last = a[a.len() - 1];
        a.push((last + b) / 2.0);
        c.push((last - b) / 2.0);
        b = (last * b).sqrt();
    }
    let n = a.len() - 1;
    let mut phi = (1u64 << n) as f64 * a[n] * u;
    for i in (1..=n).rev() {
        phi = (phi + (c[i] / a[i] * phi.sin()).clamp(-1.0, 1.0).asin()) / 2.0;
    }
    let (sn, cn) = phi.sin_cos();
    (sn, cn, (1.0 - k * k * sn * sn).sqrt())
}

/// Eccentric anomaly E from E - e sin E = M, 0 <= e < 1.
pub fn kepler_e(mean: f64, e: f64) -> f64 {
    let m = mean.rem_euclid(2.0 * std::f64::consts::PI);
    // The root is bracketed by [m - e, m + e]; Newton steps that leave the bracket are bisected.
    let (mut lo, mut hi) = (m - e, m + e);
    let mut x = m + e * m.sin();
    for _ in 0..100 {
        let f = x - e * x.sin() - m;
        if f > 0.0 { hi = x } else { lo = x }
        let mut next = x - f / (1.0 - e * x.cos());
        if !(lo..=hi).contains(&next) {
            next = (lo + hi) / 2.0;
        }
        if (next - x).abs() <= 1e-15 * (1.0 + x.abs()) {
            return next;
        }
        x = next;
    }
    x
}
