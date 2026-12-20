//! Operations that are identical in both V8 builds (except `%`, parametrised by the Smi width).
//! Everything is pure bit/IEEE arithmetic: no libm call, so no dependence on the Rust target's CRT.

const QNAN: u64 = 0x7ff8_0000_0000_0000; // V8 kNaN / quiet_NaN()
const DEFAULT_NAN: u64 = 0xfff8_0000_0000_0000; // x86 "real indefinite" (invalid SSE/x87 operation)

/// Math.sqrt (sqrtsd; invalid -> fff8000000000000).
#[inline]
pub fn sqrt(x: f64) -> f64 {
    x.sqrt()
}

/// Math.trunc.
#[inline]
pub fn trunc(x: f64) -> f64 {
    let b = x.to_bits();
    let e = ((b >> 52) & 0x7ff) as i32;
    if e >= 1075 {
        return x; // integer, inf or NaN
    }
    if e < 1023 {
        return f64::from_bits(b & 0x8000_0000_0000_0000);
    }
    let frac_bits = 1075 - e; // 1..=52
    f64::from_bits(b & !((1u64 << frac_bits) - 1))
}

/// Math.floor.
#[inline]
pub fn floor(x: f64) -> f64 {
    let t = trunc(x);
    if t > x {
        t - 1.0
    } else {
        t
    }
}

/// Math.ceil.
#[inline]
pub fn ceil(x: f64) -> f64 {
    let t = trunc(x);
    if t < x {
        t + 1.0
    } else {
        t
    }
}

/// Math.round = CSA Float64Round: c = ceil(x); c - 0.5 <= x ? c : c - 1.
#[inline]
pub fn round(x: f64) -> f64 {
    let c = ceil(x);
    if c - 0.5 <= x {
        c
    } else {
        c - 1.0
    }
}

/// Math.fround (cvtsd2ss + cvtss2sd).
#[inline]
pub fn fround(x: f64) -> f64 {
    (x as f32) as f64
}

/// `Math.f16round(x)`: the nearest half-precision value, ties to even.
pub fn f16round(x: f64) -> f64 {
    let a = x.abs();
    if a.is_nan() || a == f64::INFINITY {
        return x;
    }
    if a >= 65520.0 {
        return f64::INFINITY.copysign(x); // halfway between the largest half and 2^16
    }
    // Adding and subtracting 1.5 * 2^52 ulp(half) rounds to a multiple of ulp(half), ties to even.
    let e = ((a.to_bits() >> 52) as i32 - 1023).max(-14);
    let shift = f64::from_bits(((e - 10 + 52 + 1023) as u64) << 52) * 1.5;
    ((a + shift) - shift).copysign(x)
}

/// `Math.sign(x)`
#[inline]
pub fn sign(x: f64) -> f64 {
    if x < 0.0 {
        -1.0
    } else if x > 0.0 {
        1.0
    } else {
        x // NaN, 0 and -0
    }
}

/// `Math.abs(x)`
#[inline]
pub fn abs(x: f64) -> f64 {
    x.abs()
}

/// `Math.max(a, b)`: NaN if either is NaN, and 0 is greater than -0.
#[inline]
pub fn max(a: f64, b: f64) -> f64 {
    if a.is_nan() || b.is_nan() {
        f64::from_bits(DEFAULT_NAN)
    } else if a > b || (a == b && a.is_sign_positive()) {
        a
    } else {
        b
    }
}

/// `Math.min(a, b)`: NaN if either is NaN, and -0 is less than 0.
#[inline]
pub fn min(a: f64, b: f64) -> f64 {
    if a.is_nan() || b.is_nan() {
        f64::from_bits(DEFAULT_NAN)
    } else if a < b || (a == b && a.is_sign_negative()) {
        a
    } else {
        b
    }
}

/// `Math.clz32(x)`
#[inline]
pub fn clz32(x: f64) -> u32 {
    to_uint32(x).leading_zeros()
}

/// ToInt32 (`x | 0`).
#[inline]
pub fn to_int32(x: f64) -> i32 {
    if x.abs() < 2147483648.0 {
        return x as i32; // truncation, in range (NaN fails the test above)
    }
    let b = x.to_bits();
    let e = ((b >> 52) & 0x7ff) as i32;
    if e == 0x7ff {
        return 0;
    }
    let m = (b & 0x000f_ffff_ffff_ffff) | 0x0010_0000_0000_0000; // e >= 1054 here, normal
    let sh = e - 1075;
    let low = if sh >= 64 {
        0u64
    } else if sh >= 0 {
        m << sh
    } else {
        m >> (-sh)
    };
    let v = low as u32;
    (if b >> 63 != 0 { v.wrapping_neg() } else { v }) as i32
}

/// ToUint32 (`x >>> 0`).
#[inline]
pub fn to_uint32(x: f64) -> u32 {
    to_int32(x) as u32
}

/// Math.imul.
#[inline]
pub fn imul(a: f64, b: f64) -> i32 {
    to_int32(a).wrapping_mul(to_int32(b))
}

/// Float64Max as V8's machine operator: NaN if either is NaN.
#[inline]
fn fmax(a: f64, b: f64) -> f64 {
    if a.is_nan() || b.is_nan() {
        f64::NAN
    } else if a > b {
        a
    } else {
        b
    }
}

/// Math.hypot(a, b) = Torque FastMathHypot, 2 arguments.
#[inline]
pub fn hypot2(a: f64, b: f64) -> f64 {
    let a = a.abs();
    let b = b.abs();
    if a == f64::INFINITY || b == f64::INFINITY {
        return f64::INFINITY;
    }
    let max = fmax(a, b);
    if max.is_nan() {
        return f64::from_bits(QNAN);
    }
    if max == 0.0 {
        return 0.0;
    }
    let x = a / max;
    let y = b / max;
    (x * x + y * y).sqrt() * max
}

/// Math.hypot(a, b, c) = Torque FastMathHypot, 3 arguments.
#[inline]
pub fn hypot3(a: f64, b: f64, c: f64) -> f64 {
    let a = a.abs();
    let b = b.abs();
    let c = c.abs();
    if a == f64::INFINITY || b == f64::INFINITY || c == f64::INFINITY {
        return f64::INFINITY;
    }
    let max = fmax(fmax(a, b), c);
    if max.is_nan() {
        return f64::from_bits(QNAN);
    }
    if max == 0.0 {
        return 0.0;
    }
    let power_a = (a / max) * (a / max);
    let power_b = (b / max) * (b / max);
    let compensation = (power_a + power_b) - power_a - power_b;
    let power_c = (c / max) * (c / max) - compensation;
    (power_a + power_b + power_c).sqrt() * max
}

/// Math.hypot(...args): Torque MathHypot (fast path for <= 3 arguments, Kahan-summed slow path otherwise).
pub fn hypot(args: &[f64]) -> f64 {
    match args.len() {
        0 => 0.0,
        1 => args[0].abs(),
        2 => hypot2(args[0], args[1]),
        3 => hypot3(args[0], args[1], args[2]),
        _ => {
            let mut one_nan = false;
            let mut max = 0.0f64;
            for &v in args {
                if v.is_nan() {
                    one_nan = true;
                } else if v.abs() > max {
                    max = v.abs();
                }
            }
            if max == f64::INFINITY {
                return f64::INFINITY;
            } else if one_nan {
                return f64::from_bits(QNAN);
            } else if max == 0.0 {
                return 0.0;
            }
            let mut sum = 0.0f64;
            let mut compensation = 0.0f64;
            for &v in args {
                // NaN slots were left zero in the FixedDoubleArray (none here: one_nan returned above).
                let n = v.abs() / max;
                let summand = n * n - compensation;
                let preliminary = sum + summand;
                compensation = (preliminary - sum) - summand;
                sum = preliminary;
            }
            sum.sqrt() * max
        }
    }
}

/// Math.pow / `**`: v8::internal::math::pow special cases, then UCRT pow (both builds).
#[inline]
pub fn pow(x: f64, y: f64) -> f64 {
    if y.is_nan() {
        return f64::from_bits(QNAN);
    }
    if y.is_infinite() && (x == 1.0 || x == -1.0) {
        return f64::from_bits(QNAN);
    }
    let x = if x.is_nan() { f64::from_bits(QNAN) } else { x };
    if y == 2.0 {
        return x * x;
    } else if y == 0.5 {
        if x.is_infinite() {
            return f64::INFINITY;
        }
        return (x + 0.0).sqrt();
    }
    crate::armpow::pow(x, y)
}

/// True if `x` is held as a Smi by V8 (integral, not -0, in [-2^bits, 2^bits)).
#[inline]
fn is_smi(x: f64, bits: u32) -> bool {
    let lim = (1u64 << bits) as f64;
    x >= -lim && x < lim && trunc(x) == x && !(x == 0.0 && x.is_sign_negative())
}

/// JS `a % b`. Smi % Smi takes the integer path (x % 0 -> quiet NaN 7ff8...), everything else Float64Mod (x87
/// fprem: invalid -> fff8..., NaN operands propagate quieted). `smi_bits` = 31 (no pointer compression, Node) or
/// 30 (pointer compression, Chrome/Edge).
pub fn rem(a: f64, b: f64, smi_bits: u32) -> f64 {
    if b == 0.0 && is_smi(a, smi_bits) && is_smi(b, smi_bits) {
        return f64::from_bits(QNAN);
    }
    if a.is_nan() {
        return f64::from_bits(a.to_bits() | 0x0008_0000_0000_0000);
    }
    if b.is_nan() {
        return f64::from_bits(b.to_bits() | 0x0008_0000_0000_0000);
    }
    if a.is_infinite() || b == 0.0 {
        return f64::from_bits(DEFAULT_NAN);
    }
    fmod_finite(a, b)
}

/// After musl's fmod.c (MIT). Exact fmod for finite a, finite non-zero b (result has the sign of a).
fn fmod_finite(a: f64, b: f64) -> f64 {
    let ua = a.to_bits();
    let ub = b.to_bits();
    let sign = ua & 0x8000_0000_0000_0000;
    let mut ex = ((ua >> 52) & 0x7ff) as i64;
    let mut ey = ((ub >> 52) & 0x7ff) as i64;
    let mut ix = ua & 0x000f_ffff_ffff_ffff;
    let mut iy = ub & 0x000f_ffff_ffff_ffff;
    if (ua << 1) <= (ub << 1) {
        if (ua << 1) == (ub << 1) {
            return f64::from_bits(sign);
        }
        return a; // |a| < |b| (b infinite included)
    }
    // normalize to integer significands
    if ex == 0 {
        let lz = (ix << 12).leading_zeros() as i64;
        ex = -lz;
        ix <<= lz + 1; // leading bit now at position 52
    } else {
        ix |= 0x0010_0000_0000_0000;
    }
    if ey == 0 {
        let lz = (iy << 12).leading_zeros() as i64;
        ey = -lz;
        iy <<= lz + 1;
    } else {
        iy |= 0x0010_0000_0000_0000;
    }
    // x mod y
    while ex > ey {
        let d = ix.wrapping_sub(iy);
        if d >> 63 == 0 {
            if d == 0 {
                return f64::from_bits(sign);
            }
            ix = d;
        }
        ix <<= 1;
        ex -= 1;
    }
    let d = ix.wrapping_sub(iy);
    if d >> 63 == 0 {
        if d == 0 {
            return f64::from_bits(sign);
        }
        ix = d;
    }
    while ix >> 52 == 0 {
        ix <<= 1;
        ex -= 1;
    }
    // scale result
    let r = if ex > 0 {
        (ix - 0x0010_0000_0000_0000) | ((ex as u64) << 52)
    } else {
        ix >> (1 - ex)
    };
    f64::from_bits(r | sign)
}
