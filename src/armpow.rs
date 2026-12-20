//! `std::pow` as V8 gets it on 64-bit Windows: the C runtime (UCRT 10.0.26100) is linked into Node 24 and Edge 158,
//! and its pow is the one of Arm Optimized Routines (Szabolcs Nagy, 2018) with POW_LOG_TABLE_BITS = 7,
//! EXP_TABLE_BITS = 8, EXP_POLY_ORDER = 5 and EXP_USE_TOINT_NARROW = 1.
//!
//! Ported from math/pow.c of Arm Optimized Routines, tag v24.05; tools/gen_armpow_tables.py makes the tables from
//! the data files there. Copyright (c) 2018-2023, Arm Limited. SPDX: MIT OR Apache-2.0 WITH LLVM-exception.
//!
//! The runtime's FMA3 build is compiled with floating-point contraction. The compiled hosts were inspected to see
//! which operations are fused: every `a*b + c` of the source is. That is reproduced here with hardware FMA when the
//! CPU has it and an exact software FMA otherwise, so the bits do not depend on the CPU.
#[path = "armpow_tables.rs"]
#[rustfmt::skip]
mod tables;
use tables::*;

#[inline(always)]
fn d(u: u64) -> f64 {
    f64::from_bits(u)
}
#[inline(always)]
fn top12(x: f64) -> u32 {
    (x.to_bits() >> 52) as u32
}

const POW_N: u64 = 128;
const OFF: u64 = 0x3fe6955500000000;
const EXP_BITS: u32 = 8;
const EXP_N: u64 = 1 << EXP_BITS;
const SIGN_BIAS: u64 = 0x800 << EXP_BITS;

use crate::softfma::{Fma, HwFma, SwFma};

#[inline(always)]
fn log_inline<F: Fma>(ix: u64) -> (f64, f64) {
    let tmp = ix.wrapping_sub(OFF);
    let i = ((tmp >> (52 - 7)) % POW_N) as usize;
    let k = ((tmp as i64) >> 52) as i32;
    let iz = ix.wrapping_sub(tmp & (0xfffu64 << 52));
    let z = d(iz);
    let kd = k as f64;
    let invc = d(POW_TAB[i][0]);
    let logc = d(POW_TAB[i][1]);
    let logctail = d(POW_TAB[i][2]);
    let r = F::fma(z, invc, -1.0);
    let t1 = F::fma(kd, d(POW_LN2HI), logc);
    let t2 = t1 + r;
    let lo1 = F::fma(kd, d(POW_LN2LO), logctail);
    let lo2 = t1 - t2 + r;
    let a = &POW_POLY;
    let ar = d(a[0]) * r;
    let ar2 = r * ar;
    let ar3 = r * ar2;
    let hi = t2 + ar2;
    let lo3 = F::fma(ar, r, -ar2);
    let lo4 = t2 - hi + ar2;
    // p = ar3 * (A1 + r*A2 + ar2*(A3 + r*A4 + ar2*(A5 + r*A6))), contracted
    let q3 = F::fma(ar2, F::fma(r, d(a[6]), d(a[5])), F::fma(r, d(a[4]), d(a[3])));
    let q1 = F::fma(ar2, q3, F::fma(r, d(a[2]), d(a[1])));
    let lo = F::fma(ar3, q1, lo1 + lo2 + lo3 + lo4);
    let y = hi + lo;
    let tail = hi - y + lo;
    (y, tail)
}

#[inline(always)]
fn specialcase<F: Fma>(tmp: f64, sbits: u64, ki: u64) -> f64 {
    if ki & 0x8000_0000 == 0 {
        // k > 0, the exponent of scale might have overflowed by <= 460.
        let sbits = sbits.wrapping_sub(1009u64 << 52);
        let scale = d(sbits);
        return F::fma(scale, tmp, scale) * d(0x7f00_0000_0000_0000); // * 0x1p1009
    }
    // k < 0, need special care in the subnormal range (scale*tmp is shared, so not fused here).
    let sbits = sbits.wrapping_add(1022u64 << 52);
    let scale = d(sbits);
    let st = scale * tmp;
    let mut y = scale + st;
    if y.abs() < 1.0 {
        let one = if y < 0.0 { -1.0 } else { 1.0 };
        let lo = scale - y + st;
        let hi = one + y;
        let lo = one - hi + y + lo;
        y = (hi + lo) - one;
        if y == 0.0 {
            y = d(sbits & 0x8000_0000_0000_0000);
        }
    }
    y * d(0x0010_0000_0000_0000) // 0x1p-1022
}

#[inline(always)]
fn exp_inline<F: Fma>(x: f64, xtail: f64, sign_bias: u64) -> f64 {
    let mut abstop = top12(x) & 0x7ff;
    if abstop.wrapping_sub(0x3c9) >= 0x408 - 0x3c9 {
        if abstop.wrapping_sub(0x3c9) >= 0x8000_0000 {
            let one = 1.0 + x;
            return if sign_bias != 0 { -one } else { one };
        }
        if abstop >= 0x409 {
            let neg = x.to_bits() >> 63 != 0;
            return if neg {
                // __math_uflow(sign): +-0
                if sign_bias != 0 {
                    -0.0
                } else {
                    0.0
                }
            } else {
                // __math_oflow(sign): (+-0x1p769) * 0x1p769
                let s = if sign_bias != 0 {
                    d(0xf000_0000_0000_0000)
                } else {
                    d(0x7000_0000_0000_0000)
                };
                std::hint::black_box(s) * d(0x7000_0000_0000_0000)
            };
        }
        abstop = 0;
    }
    // EXP_USE_TOINT_NARROW, z = InvLn2N*x + Shift fused
    let kd0 = F::fma(d(EXP_INVLN2N), x, d(EXP_SHIFT));
    let ki = kd0.to_bits() >> 16;
    let kd = (ki as i32) as f64;
    let r = F::fma(kd, d(EXP_NEGLN2LON), F::fma(kd, d(EXP_NEGLN2HIN), x));
    let r = r + xtail;
    let idx = (2 * (ki % EXP_N)) as usize;
    let top = ki.wrapping_add(sign_bias) << (52 - EXP_BITS);
    let tail = d(EXP_TAB[idx]);
    let sbits = EXP_TAB[idx + 1].wrapping_add(top);
    let r2 = r * r;
    let c = &EXP_POLY;
    let tmp = F::fma(
        r2 * r2,
        F::fma(r, d(c[3]), d(c[2])),
        F::fma(r2, F::fma(r, d(c[1]), d(c[0])), r + tail),
    );
    if abstop == 0 {
        return specialcase::<F>(tmp, sbits, ki);
    }
    let scale = d(sbits);
    F::fma(scale, tmp, scale)
}

/// 0 if not an integer, 1 if odd, 2 if even (iy: non-zero finite).
#[inline(always)]
fn checkint(iy: u64) -> i32 {
    let e = (iy >> 52 & 0x7ff) as i32;
    if e < 0x3ff {
        return 0;
    }
    if e > 0x3ff + 52 {
        return 2;
    }
    if iy & ((1u64 << (0x3ff + 52 - e)) - 1) != 0 {
        return 0;
    }
    if iy & (1u64 << (0x3ff + 52 - e)) != 0 {
        return 1;
    }
    2
}

#[inline(always)]
fn zeroinfnan(i: u64) -> bool {
    (2u64.wrapping_mul(i)).wrapping_sub(1) >= 2 * f64::INFINITY.to_bits() - 1
}

#[inline(always)]
fn pow_impl<F: Fma>(x: f64, y: f64) -> f64 {
    let mut sign_bias = 0u64;
    let mut ix = x.to_bits();
    let iy = y.to_bits();
    let mut topx = top12(x);
    let topy = top12(y);
    if topx.wrapping_sub(0x001) >= 0x7ff - 0x001 || (topy & 0x7ff).wrapping_sub(0x3be) >= 0x43e - 0x3be {
        if zeroinfnan(iy) {
            if 2u64.wrapping_mul(iy) == 0 {
                return 1.0;
            }
            if ix == 1.0f64.to_bits() {
                return 1.0;
            }
            if 2u64.wrapping_mul(ix) > 2 * f64::INFINITY.to_bits()
                || 2u64.wrapping_mul(iy) > 2 * f64::INFINITY.to_bits()
            {
                return x + y;
            }
            if 2u64.wrapping_mul(ix) == 2 * 1.0f64.to_bits() {
                return 1.0;
            }
            if (2u64.wrapping_mul(ix) < 2 * 1.0f64.to_bits()) == (iy >> 63 == 0) {
                return 0.0;
            }
            return y * y;
        }
        if zeroinfnan(ix) {
            let mut x2 = x * x;
            if ix >> 63 != 0 && checkint(iy) == 1 {
                x2 = -x2;
            }
            return if iy >> 63 != 0 {
                1.0 / std::hint::black_box(x2)
            } else {
                x2
            };
        }
        // x and y are non-zero finite
        if ix >> 63 != 0 {
            let yint = checkint(iy);
            if yint == 0 {
                // __math_invalid(x): (x - x) / (x - x)
                let t = std::hint::black_box(x) - x;
                return t / t;
            }
            if yint == 1 {
                sign_bias = SIGN_BIAS;
            }
            ix &= 0x7fff_ffff_ffff_ffff;
            topx &= 0x7ff;
        }
        if (topy & 0x7ff).wrapping_sub(0x3be) >= 0x43e - 0x3be {
            if ix == 1.0f64.to_bits() {
                return 1.0;
            }
            if (topy & 0x7ff) < 0x3be {
                return if ix > 1.0f64.to_bits() { 1.0 + y } else { 1.0 - y };
            }
            return if (ix > 1.0f64.to_bits()) == (topy < 0x800) {
                std::hint::black_box(d(0x7000_0000_0000_0000)) * d(0x7000_0000_0000_0000)
            } else {
                std::hint::black_box(d(0x1000_0000_0000_0000)) * d(0x1000_0000_0000_0000)
            };
        }
        if topx == 0 {
            // subnormal x: normalize
            ix = (d(ix) * d(0x4330_0000_0000_0000)).to_bits(); // * 0x1p52
            ix &= 0x7fff_ffff_ffff_ffff;
            ix = ix.wrapping_sub(52u64 << 52);
        }
    }
    let (hi, lo) = log_inline::<F>(ix);
    let ehi = y * hi;
    let elo = F::fma(y, lo, F::fma(y, hi, -ehi));
    exp_inline::<F>(ehi, elo, sign_bias)
}

#[cfg_attr(target_arch = "x86_64", target_feature(enable = "fma"))]
unsafe fn pow_hw(x: f64, y: f64) -> f64 {
    pow_impl::<HwFma>(x, y)
}

/// `std::pow` of Node 24 / Edge 158 on an FMA3 CPU. NaN inputs: callers pass quiet NaNs (V8 quiets x).
#[inline]
pub fn pow(x: f64, y: f64) -> f64 {
    if crate::softfma::has_fma() {
        unsafe { pow_hw(x, y) }
    } else {
        pow_impl::<SwFma>(x, y)
    }
}

#[doc(hidden)]
pub fn pow_soft(x: f64, y: f64) -> f64 {
    pow_impl::<SwFma>(x, y)
}
