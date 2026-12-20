//! Double-double helpers. `A: Arith` supplies the exact product error (hardware FMA or Dekker; both exact) and a
//! multiply-add that may or may not be fused (the fast paths' error bounds hold either way, and the final
//! correctly rounded result does not depend on it).

pub trait Arith {
    /// (p, e) with p = fl(a*b), p + e = a*b exactly (no overflow/underflow).
    fn two_prod(a: f64, b: f64) -> (f64, f64);
    /// a*b + c, fused or not.
    fn mla(a: f64, b: f64, c: f64) -> f64;
}

pub struct Hw;
impl Arith for Hw {
    #[inline(always)]
    fn two_prod(a: f64, b: f64) -> (f64, f64) {
        let p = a * b;
        (p, crate::softfma::hw_fma(a, b, -p)) // only used when the CPU has FMA3
    }
    #[inline(always)]
    fn mla(a: f64, b: f64, c: f64) -> f64 {
        crate::softfma::hw_fma(a, b, c)
    }
}

pub struct Sw;
impl Arith for Sw {
    #[inline(always)]
    fn two_prod(a: f64, b: f64) -> (f64, f64) {
        const SPLIT: f64 = 134217729.0; // 2^27 + 1
        let p = a * b;
        let ca = SPLIT * a;
        let ah = ca - (ca - a);
        let al = a - ah;
        let cb = SPLIT * b;
        let bh = cb - (cb - b);
        let bl = b - bh;
        (p, ((ah * bh - p) + ah * bl + al * bh) + al * bl)
    }
    #[inline(always)]
    fn mla(a: f64, b: f64, c: f64) -> f64 {
        a * b + c
    }
}

#[inline(always)]
pub fn two_sum(a: f64, b: f64) -> (f64, f64) {
    let s = a + b;
    let bb = s - a;
    (s, (a - (s - bb)) + (b - bb))
}

/// |a| >= |b| (or a == 0)
#[inline(always)]
pub fn fast_two_sum(a: f64, b: f64) -> (f64, f64) {
    let s = a + b;
    (s, b - (s - a))
}

#[inline(always)]
pub fn dd_add(a: (f64, f64), b: (f64, f64)) -> (f64, f64) {
    let (s, e) = two_sum(a.0, b.0);
    let (t, f) = two_sum(a.1, b.1);
    let (s, e) = fast_two_sum(s, e + t);
    fast_two_sum(s, e + f)
}

#[inline(always)]
pub fn dd_mul<A: Arith>(a: (f64, f64), b: (f64, f64)) -> (f64, f64) {
    let (p, e) = A::two_prod(a.0, b.0);
    let e = e + (a.0 * b.1 + a.1 * b.0);
    fast_two_sum(p, e)
}

#[inline(always)]
pub fn dd_mul_d<A: Arith>(a: (f64, f64), b: f64) -> (f64, f64) {
    let (p, e) = A::two_prod(a.0, b);
    fast_two_sum(p, e + a.1 * b)
}

#[inline(always)]
pub fn dd_div<A: Arith>(a: (f64, f64), b: (f64, f64)) -> (f64, f64) {
    let q = a.0 / b.0;
    let (p, pe) = A::two_prod(q, b.0);
    let r = (((a.0 - p) - pe) + a.1 - q * b.1) / b.0;
    fast_two_sum(q, r)
}

#[inline(always)]
pub fn dd_sqrt<A: Arith>(a: (f64, f64)) -> (f64, f64) {
    let s = a.0.sqrt();
    let (p, pe) = A::two_prod(s, s);
    let r = (((a.0 - p) - pe) + a.1) / (2.0 * s);
    fast_two_sum(s, r)
}

/// Ziv rounding test: (hi, lo) normalized, |true - (hi + lo)| <= eps * |hi|. Some(rounded) when unambiguous.
#[inline(always)]
pub fn round_test(hi: f64, lo: f64, eps: f64) -> Option<f64> {
    let e = eps * hi.abs();
    let a = hi + (lo + e);
    let b = hi + (lo - e);
    if a == b {
        Some(a)
    } else {
        None
    }
}
