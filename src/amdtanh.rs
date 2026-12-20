//! `std::tanh` as V8 15.8 gets it on 64-bit Windows: the C runtime (UCRT 10.0.26100), whose tanh is AMD's.
//!
//! The algorithm, coefficients and tables are those of tanh.c and libm_inlines.h (`splitexp`) in
//! <https://github.com/amd/win-libm>. Copyright (c) 2002-2019 Advanced Micro Devices, Inc. SPDX: MIT.
//!
//! The runtime uses an FMA3 build; which operations it fuses was read from the compiled function.
use crate::softfma::{Fma, HwFma, SwFma};

const LEAD: [u64; 32] = [
    0x3ff0000000000000,
    0x3ff059b0d0000000,
    0x3ff0b55860000000,
    0x3ff11301d0000000,
    0x3ff172b830000000,
    0x3ff1d48730000000,
    0x3ff2387a60000000,
    0x3ff29e9df0000000,
    0x3ff306fe00000000,
    0x3ff371a730000000,
    0x3ff3dea640000000,
    0x3ff44e0860000000,
    0x3ff4bfdad0000000,
    0x3ff5342b50000000,
    0x3ff5ab07d0000000,
    0x3ff6247eb0000000,
    0x3ff6a09e60000000,
    0x3ff71f75e0000000,
    0x3ff7a11470000000,
    0x3ff8258990000000,
    0x3ff8ace540000000,
    0x3ff93737b0000000,
    0x3ff9c49180000000,
    0x3ffa5503b0000000,
    0x3ffae89f90000000,
    0x3ffb7f76f0000000,
    0x3ffc199bd0000000,
    0x3ffcb720d0000000,
    0x3ffd5818d0000000,
    0x3ffdfc9730000000,
    0x3ffea4afa0000000,
    0x3fff507650000000,
];
const TRAIL: [u64; 32] = [
    0x0000000000000000,
    0x3e48ac2ba1d73e2a,
    0x3e69f3121ec53172,
    0x3df25b50a4ebbf1b,
    0x3e68faa2f5b9bef9,
    0x3e368b9aa7805b80,
    0x3e6ceac470cd83f6,
    0x3e547f7b84b09745,
    0x3e64636e2a5bd1ab,
    0x3e5ceaa72a9c5154,
    0x3e682468446b6824,
    0x3e18624b40c4dbd0,
    0x3e54d8a89c750e5e,
    0x3e5a753e077c2a0f,
    0x3e6a90a852b19260,
    0x3e0d2ac258f87d03,
    0x3e59fcef32422cbf,
    0x3e61d8bee7ba46e2,
    0x3e4f580c36bea881,
    0x3e62999c25159f11,
    0x3e415506dadd3e2a,
    0x3e29b8bc9e8a0388,
    0x3e451f8480e3e236,
    0x3e41f12ae45a1224,
    0x3e62b5a75abd0e6a,
    0x3e47daf237553d84,
    0x3e6b0aa538444196,
    0x3e69df20d22a0798,
    0x3e69f7490e4bb40b,
    0x3e4bdcdaf5cb4656,
    0x3e452486cc2c7b9d,
    0x3e66dc8a80ce9f09,
];

#[inline(always)]
fn d(u: u64) -> f64 {
    f64::from_bits(u)
}

/// AMD splitexp(x, logbase = 1, 32/ln2, ln2/32 lead, ln2/32 trail) -> (m, z1, z2), exp(x) = 2^m (z1 + z2).
#[inline(always)]
fn splitexp<F: Fma>(x: f64) -> (i32, f64, f64) {
    const TBY: f64 = 46.16624130844683; // 32 / ln2
    const LEAD_C: f64 = 0.021660849335603416; // 0x3f962e42fe000000
    const TRAIL_C: f64 = 5.689487495325456e-11; // 0x3dcf473de6af278e
    let r = x * TBY;
    let n = (if r > 0.0 { r + 0.5 } else { r - 0.5 }) as i32; // cvttsd2si
    let j = (n & 0x1f) as usize;
    let r1 = F::fma(-LEAD_C, n as f64, x);
    let r2 = (-n) as f64 * TRAIL_C;
    let m = (n - j as i32) / 32;
    let rr = F::fma(1.0, r2, r1); // logbase = 1: r1*lb + lb*r2
    let mut p = F::fma(d(0x3f56c1728d739765), rr, d(0x3f811115b7aa905e));
    p = F::fma(p, rr, d(0x3fa5555555545d4e));
    p = F::fma(p, rr, d(0x3fc5555555548f7c));
    p = F::fma(p, rr, 0.5);
    let q = F::fma(rr * rr, p, r2) + r1;
    let f1 = d(LEAD[j]);
    let f2 = d(TRAIL[j]);
    let z2 = F::fma(f1 + f2, q, f2);
    (m, f1, z2)
}

#[inline(always)]
fn tanh_impl<F: Fma>(x: f64) -> f64 {
    let ux = x.to_bits();
    let ax = ux & 0x7fff_ffff_ffff_ffff;
    if ax < 0x3e30_0000_0000_0000 {
        return x; // |x| < 2^-28 (and +-0)
    }
    if ax > 0x7ff0_0000_0000_0000 {
        return f64::from_bits(ux | 0x0008_0000_0000_0000); // NaN, quieted
    }
    let neg = ax != ux;
    let y = d(ax);
    let z = if y > 20.0 {
        1.0
    } else if y <= 1.0 {
        let x2 = y * y;
        let x3 = x2 * y;
        let (num, den) = if y < 0.9 {
            let mut a = F::fma(-x2, d(0x3e4e82d10d09af81), d(0xbf2a387bfaf479c9));
            a = F::fma(x2, a, -d(0x3f920629b90302ae));
            a = F::fma(x2, a, -d(0x3fd189b6e8007758));
            let mut b = F::fma(x2, d(0x3f2b68b3cecad284), d(0x3f94a3d4cc7a88a9));
            b = F::fma(x2, b, d(0x3fd86cd01c4ab94c));
            b = F::fma(x2, b, d(0x3fea4e925c00b304));
            (a * x3, b)
        } else {
            let mut a = F::fma(-x2, d(0x3e48cc5a847e6cec), d(0xbf25b483c69835dd));
            a = F::fma(x2, a, -d(0x3f8defad6e212118));
            a = F::fma(x2, a, -d(0x3fcd28597c5ae288));
            let mut b = F::fma(x2, d(0x3f26af77f334e750), d(0x3f912335baec487f));
            b = F::fma(x2, b, d(0x3fd44d1459bcc5f6));
            b = F::fma(x2, b, d(0x3fe5de431d442afd));
            (a * x3, b)
        };
        num / den + y
    } else {
        let (m, z1, z2) = splitexp::<F>(y + y);
        let s = z2 + z1;
        let m1 = m / 2;
        let m2 = m - m1;
        let t = s * d(((m1 + 1023) as u64) << 52);
        let w = F::fma(t, d(((m2 + 1023) as u64) << 52), 1.0);
        1.0 - 2.0 / w
    };
    if neg {
        -z
    } else {
        z
    }
}

#[cfg_attr(target_arch = "x86_64", target_feature(enable = "fma"))]
unsafe fn tanh_hw(x: f64) -> f64 {
    tanh_impl::<HwFma>(x)
}

/// Math.tanh of Edge 158 (on an FMA3 CPU, as the host).
#[inline]
pub fn tanh(x: f64) -> f64 {
    if crate::softfma::has_fma() {
        unsafe { tanh_hw(x) }
    } else {
        tanh_impl::<SwFma>(x)
    }
}

#[doc(hidden)]
pub fn tanh_soft(x: f64) -> f64 {
    tanh_impl::<SwFma>(x)
}
