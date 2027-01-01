//! Signal analysis over an oscillogram: DFT phasors, RMS, symmetric components
//! and loop impedances.
//!
//! The per-channel methods are phasor, rms, a0, harmonic and fault.
//! Every window is the `N` samples ending
//! at (and including) the sample index, and every method returns 0 until a
//! full window is available. Phasors are RMS-scaled and **sine-referenced at
//! the newest sample**: `x[i] = √2·X·sin(ωi + ψ)` gives the phasor `X∠ψ` at `i`.
//! Symmetric components use the Fortescue transform with `a = 1∠120°`; loop
//! impedances are `U_loop / I_loop`.

use crate::trig::{cos, sin};
use num_complex::Complex64;

/// A phasor series: the fundamental-frequency complex value at each sample point
/// (for points before a full window is available the value is zero).
pub type Phasors = Vec<Complex64>;

/// Samples per nominal period: `rate / trunc(f)`
/// with unsigned integer division, from the record's integer
/// working sample rate and nominal frequency. Never a measured frequency.
/// A negative rate (an int typed into «Параметри осцилограми») divides
/// as its unsigned 32-bit pattern; a rate under f gives 0.
pub fn samples_per_period(sample_rate: f64, line_freq: f64) -> Option<usize> {
    let (rate, f) = (sample_rate.trunc(), line_freq.trunc());
    let rate = if rate < 0.0 { rate as i32 as u32 as u64 } else { rate as u64 };
    (f >= 1.0).then(|| (rate / f as u64) as usize)
}

/// The frequency a nominal period is taken from: the record's network frequency, 50 Hz in a record that names none (0: a DC
/// or a simulated one).
pub fn nominal_freq(line_freq: f64) -> f64 {
    if line_freq > 0.0 {
        line_freq
    } else {
        50.0
    }
}

/// Samples in a nominal period of a channel with a sampling rate of its own (a pasted channel, one merged at another
/// rate), rounded: its rate by the record's network frequency (#566).
pub fn own_period(own_rate: f64, line_freq: f64) -> usize {
    (own_rate / nominal_freq(line_freq)).round() as usize
}

/// The 120° rotation operator `a` of the symmetric-component transform: the pair (−0.5, √3 · 0.5), the root taken by the runtime's correctly rounded
/// `sqrt` (on 3.0) — no sin / cos and no angle (#107). The polar
/// form `1∠120°` differs from it in the last bits.
pub fn operator_a() -> Complex64 {
    Complex64::new(-0.5, 3f64.sqrt() * 0.5)
}

/// Fundamental phasor at every sample:
/// `Re = (√2/N)·Σ sin(2πk/N)·x[i−N+k]`, `Im = (√2/N)·Σ cos(2πk/N)·x[i−N+k]`,
/// k = 1..N; zero while `i < N − 1`.
pub fn sliding_phasors(samples: &[f64], n: usize) -> Phasors {
    let len = samples.len();
    let mut out = vec![Complex64::new(0.0, 0.0); len];
    if n < 2 || len < n {
        return out;
    }
    let tau = 2.0 * std::f64::consts::PI;
    let sin_t: Vec<f64> = (1..=n).map(|k| sin(tau * k as f64 / n as f64)).collect();
    let cos_t: Vec<f64> = (1..=n).map(|k| cos(tau * k as f64 / n as f64)).collect();
    let scale = 2f64.sqrt() / n as f64;
    for (i, slot) in out.iter_mut().enumerate().skip(n - 1) {
        let (mut re, mut im) = (0.0, 0.0);
        for k in 1..=n {
            let x = samples[i + k - n];
            re += sin_t[k - 1] * x;
            im += cos_t[k - 1] * x;
        }
        *slot = Complex64::new(re * scale, im * scale);
    }
    out
}

/// [`sliding_phasors`] at one sample.
pub fn phasor_at(samples: &[f64], i: usize, n: usize) -> Complex64 {
    if n < 2 || i + 1 < n || i >= samples.len() {
        return Complex64::default();
    }
    let tau = 2.0 * std::f64::consts::PI;
    let (mut re, mut im) = (0.0, 0.0);
    for k in 1..=n {
        let x = samples[i + k - n];
        let th = tau * k as f64 / n as f64;
        re += sin(th) * x;
        im += cos(th) * x;
    }
    let scale = 2f64.sqrt() / n as f64;
    Complex64::new(re * scale, im * scale)
}

/// RMS magnitude of harmonic `h` at sample `i` over the phasor window
/// (`fourie:`): `sqrt(C² + S²)·√2/N` with angles `k·(h·2π)/N`;
/// `h = 0` is `|a0|`. Zero before a full window. (A per-record gain that only non-COMTRADE loaders set
/// also scales `h = 1`.)
pub fn harmonic_rms(samples: &[f64], i: usize, n: usize, h: usize) -> f64 {
    if n == 0 || i + 1 < n || i >= samples.len() {
        return 0.0;
    }
    let window = &samples[i + 1 - n..=i];
    if h == 0 {
        return (window.iter().sum::<f64>() / n as f64).abs();
    }
    let tau = 2.0 * std::f64::consts::PI;
    let (mut c, mut s) = (0.0, 0.0);
    for (k, x) in (1..=n).zip(window) {
        let th = k as f64 * (h as f64 * tau) / n as f64;
        c += x * cos(th);
        s += x * sin(th);
    }
    (c * c + s * s).sqrt() * 2f64.sqrt() / n as f64
}

/// RMS of the full signal over a one-cycle sliding window (true RMS, all
/// harmonics + DC), returned per sample.
pub fn sliding_rms(samples: &[f64], n: usize) -> Vec<f64> {
    let len = samples.len();
    let mut out = vec![0.0; len];
    if n == 0 || len < n {
        return out;
    }
    for (i, slot) in out.iter_mut().enumerate().skip(n - 1) {
        let start = i + 1 - n;
        let mut s = 0.0;
        for m in 0..n {
            let v = samples[start + m];
            s += v * v;
        }
        *slot = (s / n as f64).sqrt();
    }
    out
}

/// DC (average) component over a one-cycle sliding window.
pub fn sliding_dc(samples: &[f64], n: usize) -> Vec<f64> {
    let len = samples.len();
    let mut out = vec![0.0; len];
    if n == 0 || len < n {
        return out;
    }
    for (i, slot) in out.iter_mut().enumerate().skip(n - 1) {
        let start = i + 1 - n;
        let s: f64 = samples[start..start + n].iter().sum();
        *slot = s / n as f64;
    }
    out
}

/// True RMS over the `n` samples ending at `i`; 0
/// before a full window.
pub fn rms_at(samples: &[f64], i: usize, n: usize) -> f64 {
    if n == 0 || i + 1 < n || i >= samples.len() {
        return 0.0;
    }
    let s: f64 = samples[i + 1 - n..=i].iter().map(|v| v * v).sum();
    (s / n as f64).sqrt()
}

/// Signed mean over the `n` samples ending at `i`; 0
/// before a full window.
pub fn a0_at(samples: &[f64], i: usize, n: usize) -> f64 {
    if n == 0 || i + 1 < n || i >= samples.len() {
        return 0.0;
    }
    samples[i + 1 - n..=i].iter().sum::<f64>() / n as f64
}

/// [`sliding_fault`] at one sample.
pub fn fault_at(samples: &[f64], i: usize, n: usize) -> f64 {
    if n == 0 || i + 1 < n || i >= samples.len() {
        return 0.0;
    }
    let d = |s: usize| {
        if s < 2 * n {
            0.0
        } else {
            samples[s] - 2.0 * samples[s - n] + samples[s - 2 * n]
        }
    };
    let sum: f64 = (1..=n).map(|k| d(i + k - n).powi(2)).sum();
    sum.sqrt() / (n as f64).sqrt()
}

/// Frequency-diagram spectrum: over the `n·periods`
/// samples ending at `i`, bin `k` (frequency `k·f/periods`) =
/// `√2·√(C²+S²)/W` with angles `j·(k·2π)/W`; bin 0 = |mean|; the record's
/// harmonic-1 gain multiplies bin 1 (even when `periods > 1`). Bins `0..=k_max`; all 0 before a full window.
pub fn spectrum(samples: &[f64], i: usize, n: usize, periods: usize, k_max: usize, gain1: f64) -> Vec<f64> {
    let w = n * periods.max(1);
    let mut out = vec![0.0; k_max + 1];
    if w == 0 || i + 1 < w || i >= samples.len() {
        return out;
    }
    let window = &samples[i + 1 - w..=i];
    let tau = 2.0 * std::f64::consts::PI;
    for (k, slot) in out.iter_mut().enumerate() {
        *slot = if k == 0 {
            (window.iter().sum::<f64>() / w as f64).abs()
        } else {
            let (mut c, mut s) = (0.0, 0.0);
            for (j, x) in (1..=w).zip(window) {
                let th = j as f64 * (k as f64 * tau) / w as f64;
                c += x * cos(th);
                s += x * sin(th);
            }
            2f64.sqrt() * (c * c + s * s).sqrt() / w as f64
        };
    }
    if k_max >= 1 {
        out[1] *= gain1;
    }
    out
}

/// Fault (emergency) component per sample: the
/// RMS over one period of the one-period-lag second difference
/// `d[s] = x[s] − 2·x[s−N] + x[s−2N]`, where terms with `s < 2N` count as 0:
/// `sqrt(Σ d²) / sqrt(N)` over the N samples ending at `i`.
pub fn sliding_fault(samples: &[f64], n: usize) -> Vec<f64> {
    let len = samples.len();
    let mut out = vec![0.0; len];
    if n == 0 {
        return out;
    }
    let d = |s: usize| {
        if s < 2 * n {
            0.0
        } else {
            samples[s] - 2.0 * samples[s - n] + samples[s - 2 * n]
        }
    };
    for (i, slot) in out.iter_mut().enumerate().skip(n - 1) {
        let sum: f64 = (1..=n).map(|k| d(i + k - n).powi(2)).sum();
        *slot = sum.sqrt() / (n as f64).sqrt();
    }
    out
}

/// Symmetric components of a three-phase phasor set at one instant.
/// Returns `(zero*3, positive, negative)` — i.e. the zero entry is `3·I0`
/// (`3·U0`), matching the tool's `3I0`/`3U0` channels.
pub fn symmetric_components(a: Complex64, b: Complex64, c: Complex64) -> (Complex64, Complex64, Complex64) {
    let op = operator_a();
    let op2 = op * op;
    let three_zero = a + b + c;
    let positive = (a + op * b + op2 * c) / 3.0;
    let negative = (a + op2 * b + op * c) / 3.0;
    (three_zero, positive, negative)
}

/// Series form of [`symmetric_components`] over aligned phasor channels.
pub fn symmetric_series(
    a: &Phasors,
    b: &Phasors,
    c: &Phasors,
) -> (Phasors, Phasors, Phasors) {
    let len = a.len().min(b.len()).min(c.len());
    let mut z = vec![Complex64::new(0.0, 0.0); len];
    let mut p = z.clone();
    let mut n = z.clone();
    for i in 0..len {
        let (zz, pp, nn) = symmetric_components(a[i], b[i], c[i]);
        z[i] = zz;
        p[i] = pp;
        n[i] = nn;
    }
    (z, p, n)
}

/// Complex loop impedance `U/I` per sample (guards against tiny currents).
pub fn impedance_series(u: &Phasors, i: &Phasors) -> Phasors {
    let len = u.len().min(i.len());
    let mut out = vec![Complex64::new(0.0, 0.0); len];
    for k in 0..len {
        if i[k].norm() > 1e-9 {
            out[k] = u[k] / i[k];
        }
    }
    out
}

/// Phase-to-phase loop impedance `Z_ab = U_ab / (I_a − I_b)` etc.
pub fn phase_phase_impedance(u_ll: &Phasors, i_a: &Phasors, i_b: &Phasors) -> Phasors {
    let len = u_ll.len().min(i_a.len()).min(i_b.len());
    let mut out = vec![Complex64::new(0.0, 0.0); len];
    for k in 0..len {
        let il = i_a[k] - i_b[k];
        if il.norm() > 1e-9 {
            out[k] = u_ll[k] / il;
        }
    }
    out
}

/// Line voltages from phase voltages: `Uab = Ua − Ub`, etc.
pub fn line_from_phase(ua: Complex64, ub: Complex64, uc: Complex64) -> (Complex64, Complex64, Complex64) {
    (ua - ub, ub - uc, uc - ua)
}

/// Absolute angle of a phasor in degrees.
pub fn angle_deg(z: Complex64) -> f64 {
    z.arg().to_degrees()
}
