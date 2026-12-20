//! Correctly rounded functions evaluated with the exact fallback only (reference implementation and fallback).
use super::bigf::{self, BF};

const QNAN: f64 = f64::from_bits(0x7ff8_0000_0000_0000);

#[inline]
fn quiet(x: f64) -> f64 {
    f64::from_bits(x.to_bits() | 0x0008_0000_0000_0000)
}

pub fn exp_slow(x: f64) -> f64 {
    if x.is_nan() {
        return quiet(x);
    }
    if x > 710.0 {
        return f64::INFINITY;
    }
    if x < -746.0 {
        return 0.0;
    }
    bigf::exp(&BF::from_f64(x)).to_f64()
}

pub fn expm1_slow(x: f64) -> f64 {
    if x.is_nan() {
        return quiet(x);
    }
    if x == 0.0 {
        return x;
    }
    if x > 710.0 {
        return f64::INFINITY;
    }
    if x < -100.0 {
        return -1.0;
    }
    bigf::expm1(&BF::from_f64(x)).to_f64()
}

fn log_special(x: f64) -> Option<f64> {
    if x.is_nan() {
        return Some(quiet(x));
    }
    if x < 0.0 {
        return Some(QNAN);
    }
    if x == 0.0 {
        return Some(f64::NEG_INFINITY);
    }
    if x == f64::INFINITY {
        return Some(x);
    }
    None
}

pub fn log_slow(x: f64) -> f64 {
    if let Some(r) = log_special(x) {
        return r;
    }
    bigf::ln(&BF::from_f64(x)).to_f64()
}
pub fn log2_slow(x: f64) -> f64 {
    if let Some(r) = log_special(x) {
        return r;
    }
    bigf::ln(&BF::from_f64(x)).div(&bigf::consts().ln2).to_f64()
}
pub fn log10_slow(x: f64) -> f64 {
    if let Some(r) = log_special(x) {
        return r;
    }
    bigf::ln(&BF::from_f64(x)).div(&bigf::consts().ln10).to_f64()
}
pub fn log1p_slow(x: f64) -> f64 {
    if x.is_nan() {
        return quiet(x);
    }
    if x < -1.0 {
        return QNAN;
    }
    if x == -1.0 {
        return f64::NEG_INFINITY;
    }
    if x == 0.0 || x == f64::INFINITY {
        return x;
    }
    bigf::ln1p(x).to_f64()
}

fn trig_special(x: f64) -> Option<f64> {
    if x.is_nan() {
        return Some(quiet(x));
    }
    if x.is_infinite() {
        return Some(QNAN);
    }
    None
}

pub fn sin_slow(x: f64) -> f64 {
    if let Some(r) = trig_special(x) {
        return r;
    }
    if x == 0.0 {
        return x;
    }
    let (q, y) = bigf::rem_pio2(x);
    let (s, c) = bigf::sin_cos(&y);
    match q {
        0 => s,
        1 => c,
        2 => s.neg(),
        _ => c.neg(),
    }
    .to_f64()
}
pub fn cos_slow(x: f64) -> f64 {
    if let Some(r) = trig_special(x) {
        return r;
    }
    if x == 0.0 {
        return 1.0;
    }
    let (q, y) = bigf::rem_pio2(x);
    let (s, c) = bigf::sin_cos(&y);
    match q {
        0 => c,
        1 => s.neg(),
        2 => c.neg(),
        _ => s,
    }
    .to_f64()
}
pub fn tan_slow(x: f64) -> f64 {
    if let Some(r) = trig_special(x) {
        return r;
    }
    if x == 0.0 {
        return x;
    }
    let (q, y) = bigf::rem_pio2(x);
    let (s, c) = bigf::sin_cos(&y);
    if q & 1 == 0 { s.div(&c) } else { c.div(&s).neg() }.to_f64()
}

pub fn asin_slow(x: f64) -> f64 {
    if x.is_nan() {
        return quiet(x);
    }
    if x.abs() > 1.0 {
        return QNAN;
    }
    if x == 0.0 {
        return x;
    }
    let c = bigf::consts();
    if x.abs() == 1.0 {
        let r = c.pi_2.to_f64();
        return if x < 0.0 { -r } else { r };
    }
    let bx = BF::from_f64(x);
    let one = BF::from_i64(1);
    let d = one.sub(&bx).mul(&one.add(&bx)).sqrt();
    bigf::atan(&bx.div(&d)).to_f64()
}

pub fn acos_slow(x: f64) -> f64 {
    if x.is_nan() {
        return quiet(x);
    }
    if x.abs() > 1.0 {
        return QNAN;
    }
    if x == 1.0 {
        return 0.0;
    }
    let c = bigf::consts();
    if x == -1.0 {
        return c.pi.to_f64();
    }
    let bx = BF::from_f64(x);
    let one = BF::from_i64(1);
    let u = one.sub(&bx).div(&one.add(&bx)).sqrt();
    bigf::atan(&u).ldexp(1).to_f64()
}

pub fn cbrt_slow(x: f64) -> f64 {
    if x.is_nan() {
        return quiet(x);
    }
    if x == 0.0 || x.is_infinite() {
        return x;
    }
    bigf::cbrt(x).to_f64()
}

pub use {
    acos_slow as acos, asin_slow as asin, cbrt_slow as cbrt, cos_slow as cos, cosh_slow as cosh, exp_slow as exp,
    expm1_slow as expm1, log10_slow as log10, log1p_slow as log1p, log2_slow as log2, log_slow as log, sin_slow as sin,
    sinh_slow as sinh, tan_slow as tan, tanh_slow as tanh,
};

/// sinh(a), a > 0 and below the overflow bound (2^-27 loses 54 of the 512 bits to cancellation).
pub fn sinh_slow(a: f64) -> f64 {
    let e = bigf::exp(&BF::from_f64(a));
    e.sub(&e.recip()).ldexp(-1).to_f64()
}

pub fn cosh_slow(a: f64) -> f64 {
    let e = bigf::exp(&BF::from_f64(a));
    e.add(&e.recip()).ldexp(-1).to_f64()
}

pub fn tanh_slow(a: f64) -> f64 {
    let e = bigf::exp(&BF::from_f64(a));
    let f = e.recip();
    e.sub(&f).div(&e.add(&f)).to_f64()
}
