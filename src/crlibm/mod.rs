//! Correctly rounded transcendentals, as V8 15.8 and later get them from LLVM libc.
//!
//! Every function has the same structure: special cases (with LLVM libc's NaN/zero/infinity conventions), a fast
//! double-double evaluation with an error bound and a rounding test, and the exact fallback in [`bigf`].
pub mod bigf;
mod dd;
mod fast;
mod llvm_atan;
pub mod slow;
#[rustfmt::skip]
mod tables;

use dd::{Hw, Sw};
use tables::{PI_2_HI, PI_HI};

const QNAN: f64 = f64::from_bits(0x7ff8_0000_0000_0000);

#[inline(always)]
fn quiet(x: f64) -> f64 {
    f64::from_bits(x.to_bits() | 0x0008_0000_0000_0000)
}

/// Run fast::$f with hardware FMA when available (same results either way: the fast paths are correctly rounded).
macro_rules! fast {
    ($f:ident ( $($a:expr),* ) ; $($p:ident),*) => {{
        #[cfg_attr(target_arch = "x86_64", target_feature(enable = "fma"))]
        unsafe fn hw($($p: f64),*) -> Option<f64> {
            fast::$f::<Hw>($($p),*)
        }
        if crate::softfma::has_fma() {
            unsafe { hw($($a),*) }
        } else {
            fast::$f::<Sw>($($a),*)
        }
    }};
}

/// Math.exp
#[inline]
pub fn exp(x: f64) -> f64 {
    if !(x > -708.0 && x < 709.0) {
        return slow::exp(x);
    }
    if x.abs() < 5.551115123125783e-17 {
        return 1.0; // |x| < 2^-54
    }
    fast!(exp(x); a).unwrap_or_else(|| slow::exp(x))
}

/// Math.expm1
#[inline]
pub fn expm1(x: f64) -> f64 {
    if !(x >= -38.0 && x < 709.0) {
        if x < -38.0 {
            return -1.0; // exp(x) < 2^-54
        }
        return slow::expm1(x);
    }
    if x.abs() < 5.551115123125783e-17 {
        return x;
    }
    fast!(expm1(x); a).unwrap_or_else(|| slow::expm1(x))
}

#[inline(always)]
fn log_special(x: f64) -> Option<f64> {
    if x > 0.0 && x < f64::INFINITY {
        return None;
    }
    Some(if x.is_nan() {
        quiet(x)
    } else if x < 0.0 {
        QNAN
    } else if x == 0.0 {
        f64::NEG_INFINITY
    } else {
        x
    })
}

/// Math.log
#[inline]
pub fn log(x: f64) -> f64 {
    if let Some(r) = log_special(x) {
        return r;
    }
    if x == 1.0 {
        return 0.0;
    }
    fast!(log(x); a).unwrap_or_else(|| slow::log(x))
}

/// Math.log2
#[inline]
pub fn log2(x: f64) -> f64 {
    if let Some(r) = log_special(x) {
        return r;
    }
    if x == 1.0 {
        return 0.0;
    }
    fast!(log2(x); a).unwrap_or_else(|| slow::log2(x))
}

/// Math.log10
#[inline]
pub fn log10(x: f64) -> f64 {
    if let Some(r) = log_special(x) {
        return r;
    }
    if x == 1.0 {
        return 0.0;
    }
    fast!(log10(x); a).unwrap_or_else(|| slow::log10(x))
}

/// Math.log1p
#[inline]
pub fn log1p(x: f64) -> f64 {
    if !(x > -1.0 && x < f64::INFINITY) {
        return slow::log1p(x);
    }
    if x.abs() < 8.673617379884035e-19 {
        return x; // |x| < 2^-60
    }
    fast!(log1p(x); a).unwrap_or_else(|| slow::log1p(x))
}

/// 2^-54
const TWO_M54: f64 = 5.551115123125783e-17;

/// Math.sin
#[inline]
pub fn sin(x: f64) -> f64 {
    let ax = x.abs();
    if ax < 1.4901161193847656e-8 {
        // |x| < 2^-26. LLVM libc writes x like this, which is off by an ulp for some |x| < 2^-1016 or so, where
        // x * 2^-54 is rounded up to half an ulp of x.
        return if x == 0.0 { x } else { x - x * TWO_M54 };
    }
    if !(ax < 1048576.0) {
        return slow::sin(x);
    }
    fast!(sin(x); a).unwrap_or_else(|| slow::sin(x))
}

/// Math.cos
#[inline]
pub fn cos(x: f64) -> f64 {
    let ax = x.abs();
    if ax < 7.450580596923828e-9 {
        return 1.0; // |x| < 2^-27
    }
    if !(ax < 1048576.0) {
        return slow::cos(x);
    }
    fast!(cos(x); a).unwrap_or_else(|| slow::cos(x))
}

/// Math.tan
#[inline]
pub fn tan(x: f64) -> f64 {
    let ax = x.abs();
    if ax < 7.450580596923828e-9 {
        return x + x * TWO_M54; // |x| < 2^-27, see sin
    }
    if !(ax < 1048576.0) {
        return slow::tan(x);
    }
    fast!(tan(x); a).unwrap_or_else(|| slow::tan(x))
}

/// Math.atan = LLVM libc atan (not correctly rounded; exact port).
#[inline]
pub fn atan(x: f64) -> f64 {
    llvm_atan::atan(x)
}

/// Math.atan2 = LLVM libc atan2 (not correctly rounded; exact port).
#[inline]
pub fn atan2(y: f64, x: f64) -> f64 {
    llvm_atan::atan2(y, x)
}

/// Math.asin
#[inline]
pub fn asin(x: f64) -> f64 {
    let ax = x.abs();
    if ax < 1.4901161193847656e-8 {
        return x; // |x| < 2^-26 (incl. +-0)
    }
    if !(ax < 1.0) {
        if ax == 1.0 {
            return if x < 0.0 { -PI_2_HI } else { PI_2_HI };
        }
        return slow::asin(x);
    }
    fast!(asin(x); a).unwrap_or_else(|| slow::asin(x))
}

/// Math.acos
#[inline]
pub fn acos(x: f64) -> f64 {
    if !(x.abs() < 1.0) {
        if x == -1.0 {
            return PI_HI;
        }
        return slow::acos(x);
    }
    fast!(acos(x); a).unwrap_or_else(|| slow::acos(x))
}

/// Math.cbrt
#[inline]
pub fn cbrt(x: f64) -> f64 {
    if x == 0.0 || !x.is_finite() {
        return slow::cbrt(x);
    }
    let y0 = crate::fdlibm::cbrt(x);
    fast!(cbrt(x, y0); a, b).unwrap_or_else(|| slow::cbrt(x))
}

/// V8 15.8: fdlibm formulas over the correctly rounded exp/expm1, and the C runtime's tanh.
pub mod v15_8 {
    use super::{exp, expm1};

    /// `Math.tanh(x)`
    #[inline]
    pub fn tanh(x: f64) -> f64 {
        crate::amdtanh::tanh(x)
    }

    /// `Math.cosh(x)`
    pub fn cosh(x: f64) -> f64 {
        const KCOSH_OVERFLOW: f64 = 710.4758600739439;
        let ix = ((x.to_bits() >> 32) as u32) & 0x7fff_ffff;
        if ix < 0x3FD6_2E43 {
            let t = expm1(x.abs());
            let w = 1.0 + t;
            if ix < 0x3C80_0000 {
                return w;
            }
            return 1.0 + (t * t) / (w + w);
        }
        if ix < 0x4036_0000 {
            let t = exp(x.abs());
            return 0.5 * t + 0.5 / t;
        }
        if ix < 0x4086_2E42 {
            return 0.5 * exp(x.abs());
        }
        if x.abs() <= KCOSH_OVERFLOW {
            let w = exp(0.5 * x.abs());
            let t = 0.5 * w;
            return t * w;
        }
        if ix >= 0x7FF0_0000 {
            return x * x;
        }
        let huge = std::hint::black_box(1.0e300f64);
        huge * huge
    }

    /// `Math.sinh(x)`
    pub fn sinh(x: f64) -> f64 {
        const KSINH_OVERFLOW: f64 = 710.4758600739439;
        const TWO_M28: f64 = 3.725290298461914e-9;
        const LOG_MAXD: f64 = 709.7822265625;
        const SHUGE: f64 = 1.0e307;
        let h = if x < 0.0 { -0.5 } else { 0.5 };
        let ax = x.abs();
        if ax < 22.0 {
            if ax < TWO_M28 {
                return x;
            }
            let t = expm1(ax);
            if ax < 1.0 {
                return h * (2.0 * t - t * t / (t + 1.0));
            }
            return h * (t + t / (t + 1.0));
        }
        if ax < LOG_MAXD {
            return h * exp(ax);
        }
        if ax <= KSINH_OVERFLOW {
            let w = exp(0.5 * ax);
            let t = h * w;
            return t * w;
        }
        x * SHUGE
    }
}

/// V8 15.9: LLVM libc, correctly rounded.
pub mod v15_9 {
    use super::dd::{Hw, Sw};
    use super::{fast, quiet, slow};

    const OVERFLOW: f64 = 710.4758600739439; // the largest argument with a finite sinh and cosh

    /// `Math.sinh(x)`
    #[inline]
    pub fn sinh(x: f64) -> f64 {
        let a = x.abs();
        if a.is_nan() {
            return quiet(x);
        }
        if a < 7.450580596923828e-9 {
            return x; // |x| < 2^-27
        }
        if a > OVERFLOW {
            return f64::INFINITY.copysign(x);
        }
        fast!(sinh(a); p).unwrap_or_else(|| slow::sinh(a)).copysign(x)
    }

    /// `Math.cosh(x)`
    #[inline]
    pub fn cosh(x: f64) -> f64 {
        let a = x.abs();
        if a.is_nan() {
            return quiet(x);
        }
        if a < 7.450580596923828e-9 {
            return 1.0;
        }
        if a > OVERFLOW {
            return f64::INFINITY;
        }
        fast!(cosh(a); p).unwrap_or_else(|| slow::cosh(a))
    }

    /// `Math.tanh(x)`
    #[inline]
    pub fn tanh(x: f64) -> f64 {
        let a = x.abs();
        if a.is_nan() {
            return quiet(x);
        }
        if a < 7.450580596923828e-9 {
            return x;
        }
        if a >= 22.0 {
            return 1.0f64.copysign(x);
        }
        fast!(tanh(a); p).unwrap_or_else(|| slow::tanh(a)).copysign(x)
    }
}

#[cfg(test)]
mod tests {
    //! Fast paths (hardware-FMA and software flavours) against the exact fallback on random inputs.
    //! `JS_MATH_XN=<n>` sets the number of inputs per function (default 20000; use e.g. 1000000 for a deep run).
    use super::*;

    struct Rng(u64);
    impl Rng {
        fn next(&mut self) -> u64 {
            self.0 ^= self.0 << 13;
            self.0 ^= self.0 >> 7;
            self.0 ^= self.0 << 17;
            self.0
        }
        fn uni(&mut self, lo: f64, hi: f64) -> f64 {
            lo + (hi - lo) * ((self.next() >> 11) as f64 / 9007199254740992.0)
        }
        fn bits(&mut self, elo: u64, ehi: u64) -> f64 {
            let r = self.next();
            let e = elo + (r >> 40) % (ehi - elo + 1);
            f64::from_bits((r & 0x800f_ffff_ffff_ffff) | (e << 52))
        }
    }

    fn gen(f: &str, rng: &mut Rng, i: usize) -> (f64, f64) {
        let k = i % 4;
        let x = match f {
            "exp" => [
                rng.uni(-708.0, 709.0),
                rng.uni(-1.0, 1.0),
                rng.bits(970, 1032),
                rng.uni(-20.0, 20.0),
            ][k],
            "expm1" => [
                rng.uni(-38.0, 709.0),
                rng.uni(-1.0, 1.0),
                rng.bits(960, 1030),
                rng.uni(-0.4, 0.4),
            ][k],
            "log" | "log2" | "log10" => [
                rng.bits(0, 2046).abs(),
                rng.uni(0.0, 4.0),
                1.0 + rng.uni(-1e-3, 1e-3),
                rng.uni(0.5, 2.0),
            ][k],
            "log1p" => [
                rng.uni(-1.0, 4.0),
                rng.bits(900, 1100),
                rng.uni(-0.01, 0.01),
                rng.bits(0, 2046).abs(),
            ][k],
            "sin" | "cos" | "tan" => {
                let m = (rng.next() % 600_000) as f64;
                [
                    rng.uni(-7.0, 7.0),
                    rng.uni(-1e6, 1e6),
                    m * std::f64::consts::FRAC_PI_2 + rng.uni(-1e-6, 1e-6),
                    rng.bits(990, 1040),
                ][k]
            }
            "atan" => [
                rng.uni(-10.0, 10.0),
                rng.bits(990, 1060),
                rng.bits(900, 1100),
                rng.uni(-1.0, 1.0),
            ][k],
            "asin" | "acos" => [
                rng.uni(-1.0, 1.0),
                1.0 - rng.bits(900, 1020).abs(),
                rng.bits(950, 1022),
                rng.uni(-0.6, 0.6),
            ][k],
            "sinh" | "cosh" => [
                rng.uni(0.0, 710.0),
                rng.uni(0.0, 1.0),
                rng.bits(996, 1032).abs(),
                rng.uni(0.0, 40.0),
            ][k],
            "tanh" => [
                rng.uni(0.0, 22.0),
                rng.uni(0.0, 1.0),
                rng.bits(996, 1026).abs(),
                rng.uni(0.0, 0.1),
            ][k],
            "cbrt" => [
                rng.uni(-100.0, 100.0),
                rng.bits(1, 2046),
                rng.bits(0, 30),
                rng.uni(-1e-3, 1e3),
            ][k],
            "atan2" => [
                rng.uni(-10.0, 10.0),
                rng.bits(900, 1150),
                rng.bits(1, 2046),
                rng.uni(-1.0, 1.0),
            ][k],
            _ => unreachable!(),
        };
        let y = [
            rng.uni(-10.0, 10.0),
            rng.bits(900, 1150),
            rng.bits(1, 2046),
            rng.uni(-1.0, 1.0),
        ][(i / 4) % 4];
        (x, y)
    }

    fn check(f: &'static str) {
        let n: usize = std::env::var("JS_MATH_XN")
            .ok()
            .and_then(|v| v.parse().ok())
            .unwrap_or(if cfg!(debug_assertions) { 400 } else { 20000 });
        let threads = 4;
        let hs: Vec<_> = (0..threads)
            .map(|t| {
                std::thread::spawn(move || {
                    let mut rng = Rng(0x243f_6a88_85a3_08d3
                        ^ (t as u64 + 1).wrapping_mul(0x9e37_79b9_7f4a_7c15)
                        ^ f.len() as u64 * 7919);
                    let (mut bad, mut fast_hits, mut total) = (0usize, 0usize, 0usize);
                    for i in (t..n).step_by(threads) {
                        let (x, y) = gen(f, &mut rng, i);
                        let (got, sw, want) = match f {
                            "exp" => (exp(x), fast::exp::<Sw>(x), slow::exp(x)),
                            "expm1" => (expm1(x), fast::expm1::<Sw>(x), slow::expm1(x)),
                            "log" => (log(x), fast::log::<Sw>(x), slow::log(x)),
                            "log2" => (log2(x), fast::log2::<Sw>(x), slow::log2(x)),
                            "log10" => (log10(x), fast::log10::<Sw>(x), slow::log10(x)),
                            "log1p" => (log1p(x), fast::log1p::<Sw>(x), slow::log1p(x)),
                            "sin" => (
                                sin(x),
                                if x.abs() < 1048576.0 { fast::sin::<Sw>(x) } else { None },
                                slow::sin(x),
                            ),
                            "cos" => (
                                cos(x),
                                if x.abs() < 1048576.0 { fast::cos::<Sw>(x) } else { None },
                                slow::cos(x),
                            ),
                            "tan" => (
                                tan(x),
                                if x.abs() < 1048576.0 { fast::tan::<Sw>(x) } else { None },
                                slow::tan(x),
                            ),
                            "asin" => (asin(x), fast::asin::<Sw>(x), slow::asin(x)),
                            "acos" => (acos(x), fast::acos::<Sw>(x), slow::acos(x)),
                            "sinh" => (v15_9::sinh(x), fast::sinh::<Sw>(x), slow::sinh(x)),
                            "cosh" => (v15_9::cosh(x), fast::cosh::<Sw>(x), slow::cosh(x)),
                            "tanh" => (v15_9::tanh(x), fast::tanh::<Sw>(x), slow::tanh(x)),
                            "cbrt" => (
                                cbrt(x),
                                if x != 0.0 && x.is_finite() {
                                    fast::cbrt::<Sw>(x, crate::fdlibm::cbrt(x))
                                } else {
                                    None
                                },
                                slow::cbrt(x),
                            ),
                            _ => unreachable!(),
                        };
                        total += 1;
                        let same = |a: f64, b: f64| a.to_bits() == b.to_bits() || (a.is_nan() && b.is_nan());
                        if !same(got, want) {
                            bad += 1;
                            if bad < 5 {
                                eprintln!(
                                    "{f}({x:e}, {y:e}): got {:016x} want {:016x}",
                                    got.to_bits(),
                                    want.to_bits()
                                );
                            }
                        }
                        if let Some(s) = sw {
                            fast_hits += 1;
                            // the Sw fast path is only valid where the front end would call it
                            let valid = match f {
                                "exp" => x > -708.0 && x < 709.0 && x.abs() >= 5.6e-17,
                                "expm1" => x >= -38.0 && x < 709.0 && x.abs() >= 5.6e-17,
                                "log" | "log2" | "log10" => x > 0.0 && x.is_finite() && x != 1.0,
                                "log1p" => x > -1.0 && x.is_finite() && x.abs() >= 8.7e-19,
                                "atan" => x.abs() >= 7.46e-9 && x.abs() <= 18014398509481984.0,
                                "asin" => x.abs() >= 1.5e-8 && x.abs() < 1.0,
                                "acos" => x.abs() < 1.0,
                                "sinh" | "cosh" => x <= 710.4758600739439,
                                "cbrt" | "atan2" | "tanh" => true,
                                _ => x.abs() >= 1.5e-8,
                            };
                            if valid && !same(s, want) {
                                bad += 1;
                                eprintln!("{f} SW({x:e}): got {:016x} want {:016x}", s.to_bits(), want.to_bits());
                            }
                        }
                    }
                    (bad, fast_hits, total)
                })
            })
            .collect();
        let (mut bad, mut hits, mut total) = (0, 0, 0);
        for h in hs {
            let (b, fh, t) = h.join().unwrap();
            bad += b;
            hits += fh;
            total += t;
        }
        eprintln!("{f}: {total} inputs, {bad} mismatches, sw fast-path hits {hits}");
        assert_eq!(bad, 0, "{f}");
    }

    #[test]
    fn x_exp() {
        check("exp")
    }
    #[test]
    fn x_expm1() {
        check("expm1")
    }
    #[test]
    fn x_log() {
        check("log")
    }
    #[test]
    fn x_log2() {
        check("log2")
    }
    #[test]
    fn x_log10() {
        check("log10")
    }
    #[test]
    fn x_log1p() {
        check("log1p")
    }
    #[test]
    fn x_sin() {
        check("sin")
    }
    #[test]
    fn x_cos() {
        check("cos")
    }
    #[test]
    fn x_tan() {
        check("tan")
    }
    #[test]
    fn x_asin() {
        check("asin")
    }
    #[test]
    fn x_acos() {
        check("acos")
    }
    #[test]
    fn x_sinh() {
        check("sinh")
    }
    #[test]
    fn x_cosh() {
        check("cosh")
    }
    #[test]
    fn x_tanh() {
        check("tanh")
    }
    #[test]
    fn x_cbrt() {
        check("cbrt")
    }
}
