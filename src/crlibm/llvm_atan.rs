//! Exact ports of LLVM libc's double `atan` and `atan2` (libc/src/__support/math/atan.h, atan2.h, atan_utils.h,
//! SPDX: Apache-2.0 WITH LLVM-exception). Unlike the other LLVM libc functions V8 15.8 uses, these
//! two have no accurate (Ziv) pass, so they are NOT correctly rounded: e.g. atan(x) = x for |x| < 2^-26, and
//! atan2 of an underflowing ratio returns +-0 by the const-term rule. They are reproduced operation by operation,
//! for a build without FMA (Chrome's x86-64 baseline: fputil::multiply_add = a*b + c, two roundings).
use super::dd::{Arith, Sw};

include!("llvm_atan_table.rs");

type DD = (f64, f64); // (hi, lo)

#[inline(always)]
fn exact_add(a: f64, b: f64) -> DD {
    // FAST2SUM
    let hi = a + b;
    let t = hi - a;
    (hi, b - t)
}

#[inline(always)]
fn add(a: DD, b: DD) -> DD {
    let r = exact_add(a.0, b.0);
    let lo = a.1 + b.1;
    let r_lo = r.1 + lo;
    exact_add(r.0, r_lo)
}

#[inline(always)]
fn exact_mult(a: f64, b: f64) -> DD {
    Sw::two_prod(a, b) // Dekker; exact, so identical to LLVM's split-based exact_mult
}

#[inline(always)]
fn div(a: DD, b: DD) -> DD {
    let q = 1.0 / b.0;
    let hi = a.0 * q;
    let bh = exact_mult(b.0, -hi);
    let bl = exact_mult(b.1, -hi);
    let e_hi = (a.0 + bh.0) + bh.1;
    let e_lo = (a.1 + bl.0) + bl.1;
    (hi, q * (e_hi + e_lo))
}

#[inline(always)]
fn nearest_integer(x: f64) -> f64 {
    if x < 9007199254740992.0 && x > -9007199254740992.0 {
        if x < 0.0 {
            (x - 4503599627370496.0) + 4503599627370496.0
        } else {
            (x + 4503599627370496.0) - 4503599627370496.0
        }
    } else {
        x
    }
}

#[inline(always)]
fn atan_eval(x: DD) -> DD {
    let x_hi_sq = x.0 * x.0;
    let c0 = x_hi_sq * f64::from_bits(0x3fc999999999999a) - f64::from_bits(0x3fd5555555555555);
    let c1 = x_hi_sq * f64::from_bits(0x3fbc71c71c71c71c) - f64::from_bits(0x3fc2492492492492);
    let x_hi_3 = x_hi_sq * x.0;
    let x_hi_4 = x_hi_sq * x_hi_sq;
    let d0 = x_hi_4 * c1 + c0;
    let d1 = (x_hi_4 - x_hi_sq) * x.1 + x.1;
    (x.0, x_hi_3 * d0 + d1)
}

const PI: DD = (f64::from_bits(0x400921fb54442d18), f64::from_bits(0x3ca1a62633145c07));
const MPI: DD = (f64::from_bits(0xc00921fb54442d18), f64::from_bits(0xbca1a62633145c07));
const PI_OVER_2: DD = (f64::from_bits(0x3ff921fb54442d18), f64::from_bits(0x3c91a62633145c07));
const MPI_OVER_2: DD = (f64::from_bits(0xbff921fb54442d18), f64::from_bits(0xbc91a62633145c07));
const PI_OVER_4: DD = (f64::from_bits(0x3fe921fb54442d18), f64::from_bits(0x3c81a62633145c07));
const THREE_PI_OVER_4: DD = (f64::from_bits(0x4002d97c7f3321d2), f64::from_bits(0x3c9a79394c9e8a0a));
const ZERO: DD = (0.0, 0.0);
const MZERO: DD = (-0.0, -0.0);

#[inline(always)]
fn is_neg(s: bool) -> f64 {
    if s {
        -1.0
    } else {
        1.0
    }
}

/// LLVM libc atan (double).
pub fn atan(x: f64) -> f64 {
    let bits = x.to_bits();
    let x_sign = bits >> 63 != 0;
    let x_abs = bits & 0x7fff_ffff_ffff_ffff;
    let x_exp = (x_abs >> 52) as i32 - 1023;
    if x_exp < 0 {
        if x_exp < -26 {
            if x == 0.0 {
                return x;
            }
            return x + (-f64::from_bits(0x3c90_0000_0000_0000)) * x; // sub_multiply(x, 2^-54, x)
        }
        let x_d = f64::from_bits(x_abs);
        let k = nearest_integer(64.0 * x_d);
        let idx = k as usize;
        let k = k * 0.015625;
        let num = (x_d - k, 0.0);
        let den_hi = x_d * k + 1.0;
        let prod = exact_mult(x_d, k);
        let den_lo = ((1.0 - den_hi) + prod.0) + prod.1;
        let x_r = div(num, (den_hi, den_lo));
        let p = atan_eval(x_r);
        let c0 = exact_add(ATAN_I[idx].0, p.0);
        let c1 = c0.1 + (ATAN_I[idx].1 + p.1);
        return is_neg(x_sign) * (c0.0 + c1);
    }
    if x_exp >= 53 {
        if x.is_nan() {
            if bits & 0x0008_0000_0000_0000 == 0 {
                return f64::from_bits(0x7ff8_0000_0000_0000); // signaling -> default quiet NaN
            }
            return x;
        }
        let s = is_neg(x_sign);
        return s * PI_OVER_2.0 + s * PI_OVER_2.1;
    }
    let x_d = f64::from_bits(x_abs);
    let y = 1.0 / x_d;
    let k = nearest_integer(64.0 * y);
    let idx = k as usize;
    let k = k * 0.015625;
    let den = exact_add(x_d, k);
    let num_hi = 1.0 + (-x_d) * k; // sub_multiply(1.0, x_d, k)
    let prod = exact_mult(x_d, k);
    let num_lo = ((1.0 - num_hi) - prod.0) - prod.1;
    let x_r = div((num_hi, num_lo), den);
    let p = atan_eval(x_r);
    let c0 = exact_add(MPI_OVER_2.0, ATAN_I[idx].0);
    let c1 = exact_add(c0.0, p.0);
    let c2 = c1.1 + (c0.1 + p.1) + (ATAN_I[idx].1 + MPI_OVER_2.1);
    is_neg(!x_sign) * (c1.0 + c2)
}

/// LLVM libc atan2 (double).
pub fn atan2(y: f64, x: f64) -> f64 {
    let x_sign = x.to_bits() >> 63 != 0;
    let y_sign = y.to_bits() >> 63 != 0;
    let x_abs = x.to_bits() & 0x7fff_ffff_ffff_ffff;
    let y_abs = y.to_bits() & 0x7fff_ffff_ffff_ffff;
    let recip = x_abs < y_abs;
    let min_abs = if recip { x_abs } else { y_abs };
    let max_abs = if !recip { x_abs } else { y_abs };
    let mut min_exp = (min_abs >> 52) as u32;
    let mut max_exp = (max_abs >> 52) as u32;
    let mut num = f64::from_bits(min_abs);
    let mut den = f64::from_bits(max_abs);
    if max_exp > 0x7ff - 128 || min_exp < 128 {
        if x.is_nan() || y.is_nan() {
            return f64::from_bits(0x7ff8_0000_0000_0000);
        }
        let x_except = if x == 0.0 {
            0
        } else if f64::from_bits(x_abs).is_infinite() {
            2
        } else {
            1
        };
        let y_except = if y == 0.0 {
            0
        } else if f64::from_bits(y_abs).is_infinite() {
            2
        } else {
            1
        };
        if x_except != 1 || y_except != 1 {
            const EXCEPTS: [[[DD; 2]; 3]; 3] = [
                [[ZERO, PI], [ZERO, PI], [ZERO, PI]],
                [[PI_OVER_2, PI_OVER_2], [ZERO, ZERO], [ZERO, PI]],
                [
                    [PI_OVER_2, PI_OVER_2],
                    [PI_OVER_2, PI_OVER_2],
                    [PI_OVER_4, THREE_PI_OVER_4],
                ],
            ];
            let r = EXCEPTS[y_except][x_except][x_sign as usize];
            let s = is_neg(y_sign);
            return s * r.0 + s * r.1;
        }
        let scale_up = min_exp < 128;
        let scale_down = max_exp > 0x7ff - 128;
        if scale_up {
            num *= 18446744073709551616.0; // 2^64
            if !scale_down {
                den *= 18446744073709551616.0;
            }
        } else if scale_down {
            den *= 5.421010862427522e-20; // 2^-64
            if !scale_up {
                num *= 5.421010862427522e-20;
            }
        }
        min_exp = (num.to_bits() >> 52) as u32;
        max_exp = (den.to_bits() >> 52) as u32;
    }
    let final_sign = is_neg((x_sign != y_sign) != recip);
    const CONST_ADJ: [[[DD; 2]; 2]; 2] = [
        [[ZERO, MPI_OVER_2], [MZERO, MPI_OVER_2]],
        [[MPI, PI_OVER_2], [MPI, PI_OVER_2]],
    ];
    let const_term = CONST_ADJ[x_sign as usize][y_sign as usize][recip as usize];
    let exp_diff = max_exp.wrapping_sub(min_exp);
    if exp_diff > 54 {
        return final_sign * const_term.0 + final_sign * (const_term.1 + num / den);
    }
    let k = nearest_integer(64.0 * num / den);
    let idx = k as usize;
    let k = k * 0.015625;
    let num_k = exact_mult(num, k);
    let den_k = exact_mult(den, k);
    let num_dd = exact_add(num - den_k.0, -den_k.1);
    let den_dd = exact_add(den, num_k.0);
    let den_dd = (den_dd.0, den_dd.1 + num_k.1);
    let q = div(num_dd, den_dd);
    let p = atan_eval(q);
    let r = add(const_term, add(ATAN_I[idx], p));
    final_sign * r.0 + final_sign * r.1
}
