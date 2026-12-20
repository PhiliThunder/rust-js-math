//! Exact software fused multiply-add (round to nearest even), used where the reference code is FMA3 code and
//! the CPU has no FMA. Pure integer arithmetic.

#[inline]
fn decompose(x: f64) -> (u64, i32) {
    // |x| = m * 2^e, x finite non-zero
    let b = x.to_bits();
    let ex = ((b >> 52) & 0x7ff) as i32;
    let fr = b & 0x000f_ffff_ffff_ffff;
    if ex == 0 {
        (fr, -1074)
    } else {
        (fr | 0x0010_0000_0000_0000, ex - 1075)
    }
}

pub fn fma(a: f64, b: f64, c: f64) -> f64 {
    if !a.is_finite() || !b.is_finite() || a == 0.0 || b == 0.0 {
        return a * b + c;
    }
    if !c.is_finite() {
        return c + c;
    }
    let (ma, ea) = decompose(a);
    let (mb, eb) = decompose(b);
    let sp = (a.to_bits() ^ b.to_bits()) >> 63;
    let mut p = (ma as u128) * (mb as u128);
    let mut ep = ea + eb;
    // place the leading bit at 124
    let lz = p.leading_zeros() as i32; // msb = 127 - lz
    let sh = 124 - (127 - lz);
    p <<= sh;
    ep -= sh;
    if c == 0.0 {
        return round(sp, p, ep);
    }
    let (mc0, ec0) = decompose(c);
    let sc = c.to_bits() >> 63;
    let mut q = mc0 as u128;
    let lzq = q.leading_zeros() as i32;
    let shq = 124 - (127 - lzq);
    q <<= shq;
    let eq = ec0 - shq;
    // align
    let (mut hi_m, hi_e, hi_s, mut lo_m, lo_e, lo_s) = if ep >= eq {
        (p, ep, sp, q, eq, sc)
    } else {
        (q, eq, sc, p, ep, sp)
    };
    let dsh = (hi_e - lo_e) as u32;
    if dsh > 0 {
        if dsh >= 127 {
            lo_m = (lo_m != 0) as u128;
        } else {
            let sticky = (lo_m & ((1u128 << dsh) - 1)) != 0;
            lo_m = (lo_m >> dsh) | sticky as u128;
        }
    }
    let (r, s) = if hi_s == lo_s {
        (hi_m + lo_m, hi_s)
    } else if hi_m >= lo_m {
        hi_m -= lo_m;
        (hi_m, hi_s)
    } else {
        (lo_m - hi_m, lo_s)
    };
    if r == 0 {
        return 0.0;
    }
    round(s, r, hi_e)
}

/// Round sign * m * 2^e (m != 0, m < 2^126) to the nearest double, ties to even.
fn round(sign: u64, m: u128, e: i32) -> f64 {
    let msb = 127 - m.leading_zeros() as i32;
    let mut shift = msb - 52;
    if e + shift < -1074 {
        shift = -1074 - e;
    }
    let (mut mm, mut ee) = if shift > 0 {
        if shift >= 128 {
            (0u64, e + shift) // cannot happen for fma operands, kept for safety
        } else {
            let kept = m >> shift;
            let rem = m & ((1u128 << shift) - 1);
            let half = 1u128 << (shift - 1);
            let mut k = kept as u64;
            if rem > half || (rem == half && (k & 1) == 1) {
                k += 1;
            }
            (k, e + shift)
        }
    } else {
        ((m << (-shift)) as u64, e + shift)
    };
    if mm == 1u64 << 53 {
        mm >>= 1;
        ee += 1;
    }
    let bits = if mm >= 1u64 << 52 {
        let be = ee + 1075;
        if be >= 2047 {
            0x7ff0_0000_0000_0000
        } else {
            ((be as u64) << 52) | (mm - (1u64 << 52))
        }
    } else {
        mm // subnormal (ee == -1074) or zero
    };
    f64::from_bits(bits | (sign << 63))
}

/// Fused multiply-add provider for code that mirrors FMA3 machine code: hardware (inside
/// `#[cfg_attr(target_arch = "x86_64", target_feature(enable = "fma"))]` functions) or the exact software emulation above (same results).
pub(crate) trait Fma {
    fn fma(a: f64, b: f64, c: f64) -> f64;
}
pub(crate) struct HwFma;
impl Fma for HwFma {
    #[inline(always)]
    fn fma(a: f64, b: f64, c: f64) -> f64 {
        hw_fma(a, b, c)
    }
}

/// One vfmadd231sd. Only called when the CPU has FMA3 (checked by the callers). The intrinsic is used instead of
/// `f64::mul_add`, which in an unoptimized build becomes a call to the CRT `fma` (mingw's, not exact).
#[inline(always)]
pub(crate) fn hw_fma(a: f64, b: f64, c: f64) -> f64 {
    #[cfg(target_arch = "x86_64")]
    {
        use std::arch::x86_64::*;
        unsafe { _mm_cvtsd_f64(_mm_fmadd_sd(_mm_set_sd(a), _mm_set_sd(b), _mm_set_sd(c))) }
    }
    #[cfg(not(target_arch = "x86_64"))]
    {
        fma(a, b, c) // no hardware FMA (e.g. wasm32): the exact software FMA, same bits
    }
}

/// The CPU has FMA3 (x86-64 only; other targets take the software FMA paths, which give the same bits).
#[inline]
pub(crate) fn has_fma() -> bool {
    #[cfg(target_arch = "x86_64")]
    {
        std::arch::is_x86_feature_detected!("fma")
    }
    #[cfg(not(target_arch = "x86_64"))]
    {
        false
    }
}
pub(crate) struct SwFma;
impl Fma for SwFma {
    #[inline(always)]
    fn fma(a: f64, b: f64, c: f64) -> f64 {
        fma(a, b, c)
    }
}

#[cfg(test)]
mod tests {
    #[test]
    fn soft_fma_matches_hardware() {
        if !super::has_fma() {
            return;
        }
        #[cfg_attr(target_arch = "x86_64", target_feature(enable = "fma"))]
        unsafe fn hw(a: f64, b: f64, c: f64) -> f64 {
            super::hw_fma(a, b, c)
        }
        let mut s = 0x1234_5678_9abc_def0u64;
        let mut next = || {
            s ^= s << 13;
            s ^= s >> 7;
            s ^= s << 17;
            s
        };
        for i in 0..2_000_000u32 {
            let mut v = [0f64; 3];
            for x in v.iter_mut() {
                let r = next();
                *x = match i % 4 {
                    0 => f64::from_bits(r),
                    1 => f64::from_bits((r & 0x800f_ffff_ffff_ffff) | ((0x3c0 + (r >> 52) % 128) << 52)),
                    2 => f64::from_bits((r & 0x800f_ffff_ffff_ffff) | (((r >> 52) % 64) << 52)),
                    _ => f64::from_bits((r & 0x800f_ffff_ffff_ffff) | ((0x3fe + (r >> 52) % 4) << 52)),
                };
            }
            if i % 8 == 7 {
                v[2] = -(v[0] * v[1]);
            }
            let h = unsafe { hw(v[0], v[1], v[2]) };
            let g = super::fma(v[0], v[1], v[2]);
            assert!(
                h.to_bits() == g.to_bits() || (h.is_nan() && g.is_nan()),
                "{:?} hw {:e} sw {:e}",
                v,
                h,
                g
            );
        }
    }
}
