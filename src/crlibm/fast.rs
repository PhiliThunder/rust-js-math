//! Fast double-double evaluations with error bounds. Each returns None when the rounding test cannot decide (or the
//! input is outside the fast range); the caller then uses the exact fallback. The results are correctly rounded, so
//! they do not depend on the Arith flavour (hardware FMA or not).
use super::dd::*;
use super::tables::*;

#[inline(always)]
fn d(u: u64) -> f64 {
    f64::from_bits(u)
}

const SHIFT: f64 = 6755399441055744.0; // 1.5 * 2^52: round-to-nearest-integer trick
const THIRD: (f64, f64) = (f64::from_bits(0x3fd5555555555555), f64::from_bits(0x3c75555555555555));
const SIXTH: (f64, f64) = (f64::from_bits(0x3fc5555555555555), f64::from_bits(0x3c65555555555555));

/// c * a^3 as dd (relative error ~2^-100), c a dd constant.
#[inline(always)]
fn cube_times<A: Arith>(ah: f64, c: (f64, f64)) -> (f64, f64) {
    let (z, ze) = A::two_prod(ah, ah);
    let (c3, c3e) = A::two_prod(z, ah);
    let c3e = c3e + ze * ah;
    let (u, ue) = A::two_prod(c3, c.0);
    (u, ue + (c3 * c.1 + c3e * c.0))
}

// ------------------------------------------------------------------------------------------------ exp

/// exp(x) = 2^m * (t + t*p) with t = 2^(j/4096) (dd) and p = expm1(r) (dd), |r| <= ln2/8192.
/// Valid for |x| < ~2^22 * ln2/4096 (here |x| <= 745). Absolute error of t*(1+p) ~2^-78.
#[inline(always)]
fn exp_core<A: Arith>(x: f64) -> (i64, (f64, f64), (f64, f64)) {
    let kd = (x * EXP_INV_L + SHIFT) - SHIFT;
    let k = kd as i64;
    let t1 = x - kd * EXP_L1; // exact
    let t2 = kd * EXP_L2; // exact
    let (r_hi, r_lo) = two_sum(t1, -t2);
    let r_lo = r_lo - kd * EXP_L3;
    let (r_hi, r_lo) = fast_two_sum(r_hi, r_lo);
    // p = r + r^2/2 + r^3/6 + r^4/24 + r^5/120 + r^6/720
    let (q, qe) = A::two_prod(r_hi, r_hi); // r_hi^2
    let h = 0.5 * q;
    let tail = A::mla(
        q * r_hi,
        A::mla(
            r_hi,
            A::mla(r_hi, A::mla(r_hi, 1.0 / 720.0, 1.0 / 120.0), 1.0 / 24.0),
            1.0 / 6.0,
        ),
        0.5 * qe + r_hi * r_lo,
    );
    let (p_hi, p_lo) = fast_two_sum(r_hi, h);
    let p_lo = p_lo + (r_lo + tail);
    let j1 = ((k >> 6) & 63) as usize;
    let j2 = (k & 63) as usize;
    let m = k >> 12;
    let t = dd_mul::<A>(EXP2_T1[j1], EXP2_T2[j2]);
    (m, t, (p_hi, p_lo))
}

#[inline(always)]
fn exp_assemble<A: Arith>(t: (f64, f64), p: (f64, f64)) -> (f64, f64) {
    // t + t*p
    let (u, ue) = A::two_prod(t.0, p.0);
    let (s, se) = two_sum(t.0, u);
    let lo = se + (t.1 + ue + t.0 * p.1 + t.1 * p.0);
    fast_two_sum(s, lo)
}

#[inline(always)]
fn pow2(m: i64) -> f64 {
    f64::from_bits(((m + 1023) as u64) << 52)
}

/// x finite, not tiny, -708 < x < 709.
#[inline(always)]
pub fn exp<A: Arith>(x: f64) -> Option<f64> {
    let (m, t, p) = exp_core::<A>(x);
    let (hi, lo) = exp_assemble::<A>(t, p);
    let r = round_test(hi, lo, d(0x3af0_0000_0000_0000))?; // 2^-80
    Some(r * pow2(m))
}

/// x finite, 2^-54 <= |x|, -38 <= x < 709.
#[inline(always)]
pub fn expm1<A: Arith>(x: f64) -> Option<f64> {
    let ax = x.abs();
    if ax < 0.0009765625 {
        // x + x^2/2 + ... + x^7/5040
        let (q, qe) = A::two_prod(x, x);
        let (h, l) = fast_two_sum(x, 0.5 * q);
        let c = A::mla(
            x,
            A::mla(
                x,
                A::mla(x, A::mla(x, 1.0 / 5040.0, 1.0 / 720.0), 1.0 / 120.0),
                1.0 / 24.0,
            ),
            1.0 / 6.0,
        );
        let l = l + A::mla(q * x, c, 0.5 * qe);
        let (h, l) = fast_two_sum(h, l);
        return round_test(h, l, d(0x3b90_0000_0000_0000)); // 2^-70
    }
    let (m, t, p) = exp_core::<A>(x);
    let (hi, lo) = if m == 0 {
        // (t - 1) + t*p, t - 1 exact
        let (u, ue) = A::two_prod(t.0, p.0);
        let tm1 = t.0 - 1.0;
        let (s, se) = two_sum(tm1, u);
        let lo = se + (t.1 + ue + t.0 * p.1 + t.1 * p.0);
        fast_two_sum(s, lo)
    } else {
        let (e_hi, e_lo) = exp_assemble::<A>(t, p);
        let sc = pow2(m);
        dd_add((e_hi * sc, e_lo * sc), (-1.0, 0.0))
    };
    round_test(hi, lo, d(0x3b90_0000_0000_0000)) // 2^-70
}

// ------------------------------------------------------------------------------------------------ log

/// log1p(r) for |r| <= 2^-8.5, r = (r_hi, r_lo) exact dd. Relative error ~2^-78.
#[inline(always)]
fn log1p_small<A: Arith>(r_hi: f64, r_lo: f64) -> (f64, f64) {
    let (q, qe) = A::two_prod(r_hi, r_hi);
    let (h, l) = fast_two_sum(r_hi, -0.5 * q);
    let (c3, c3e) = cube_times::<A>(r_hi, THIRD); // r^3 / 3
    let (h, l2) = two_sum(h, c3);
    // r^4 (-1/4 + r/5 - r^2/6 + r^3/7 - r^4/8 + r^5/9)
    let r = r_hi;
    let c = A::mla(
        r,
        A::mla(
            r,
            A::mla(r, A::mla(r, A::mla(r, 1.0 / 9.0, -1.0 / 8.0), 1.0 / 7.0), -1.0 / 6.0),
            0.2,
        ),
        -0.25,
    );
    let l = l + l2 + (c3e + r_lo - (0.5 * qe + r_hi * r_lo) + (q * q) * c);
    fast_two_sum(h, l)
}

/// For finite x > 0: (e, log(m)) with x = 2^e * m, log(m) as dd.
#[inline(always)]
fn log_core<A: Arith>(x: f64) -> (i64, (f64, f64)) {
    let mut ix = x.to_bits();
    let mut adj = 0i64;
    if ix < 0x0010_0000_0000_0000 {
        ix = (x * d(0x4330_0000_0000_0000)).to_bits(); // * 2^52
        adj = -52;
    }
    let tmp = ix.wrapping_sub(0x3fe8_0000_0000_0000); // 0.75
    let e = ((tmp as i64) >> 52) + adj;
    let m = d(ix.wrapping_sub(tmp & 0xfff0_0000_0000_0000)); // [0.75, 1.5)
    let jf = ((m - 1.0) * 256.0 + SHIFT) - SHIFT;
    let j = (jf as i64 + 64) as usize;
    let c = LOG_C[j];
    let m_hi = d(m.to_bits() & 0xffff_ffff_f800_0000);
    let m_lo = m - m_hi;
    let a = m_hi * c - 1.0; // exact
    let (r_hi, r_lo) = two_sum(a, m_lo * c);
    let l1 = log1p_small::<A>(r_hi, r_lo);
    let lm = if j == 64 { l1 } else { dd_add(LOG_NEG_LOG_C[j], l1) };
    (e, lm)
}

const EPS_LOG: u64 = 0x3b70_0000_0000_0000; // 2^-72

/// x normal or subnormal, finite, > 0, x != 1.
#[inline(always)]
pub fn log<A: Arith>(x: f64) -> Option<f64> {
    let (e, lm) = log_core::<A>(x);
    let (hi, lo) = if e == 0 {
        lm
    } else {
        let ef = e as f64;
        let a = (ef * LN2_HI42, ef * LN2_LO42); // ef*LN2_HI42 exact
        dd_add(fast_two_sum(a.0, a.1), lm)
    };
    round_test(hi, lo, d(EPS_LOG))
}

#[inline(always)]
pub fn log2<A: Arith>(x: f64) -> Option<f64> {
    let (e, lm) = log_core::<A>(x);
    let l2 = dd_mul::<A>(lm, (INV_LN2_HI, INV_LN2_LO));
    let (hi, lo) = if e == 0 { l2 } else { dd_add((e as f64, 0.0), l2) };
    round_test(hi, lo, d(EPS_LOG))
}

#[inline(always)]
pub fn log10<A: Arith>(x: f64) -> Option<f64> {
    let (e, lm) = log_core::<A>(x);
    let l10 = dd_mul::<A>(lm, (INV_LN10_HI, INV_LN10_LO));
    let (hi, lo) = if e == 0 {
        l10
    } else {
        dd_add(dd_mul_d::<A>((LOG10_2_HI, LOG10_2_LO), e as f64), l10)
    };
    round_test(hi, lo, d(EPS_LOG))
}

/// x finite, > -1, |x| >= 2^-60.
#[inline(always)]
pub fn log1p<A: Arith>(x: f64) -> Option<f64> {
    if x.abs() < 0.001953125 {
        let (hi, lo) = log1p_small::<A>(x, 0.0);
        return round_test(hi, lo, d(EPS_LOG));
    }
    let (a_hi, a_lo) = two_sum(1.0, x);
    let (e, lm) = log_core::<A>(a_hi);
    let delta = a_lo / a_hi;
    let lm = dd_add(lm, (delta, 0.0));
    let (hi, lo) = if e == 0 {
        lm
    } else {
        let ef = e as f64;
        dd_add(fast_two_sum(ef * LN2_HI42, ef * LN2_LO42), lm)
    };
    round_test(hi, lo, d(EPS_LOG))
}

// ------------------------------------------------------------------------------------------------ sin / cos / tan

/// x = k pi/2 + y for |x| < 2^20 * pi/2: (k mod 4, y as dd, absolute error bound of y).
#[inline(always)]
fn reduce<A: Arith>(x: f64) -> (u32, (f64, f64), f64) {
    if x.abs() <= PI_4_HI {
        return (0, (x, 0.0), 0.0);
    }
    let kd = (x * INV_PIO2 + SHIFT) - SHIFT;
    let t1 = x - kd * PIO2_1; // exact
    let (y1, y1e) = two_sum(t1, -(kd * PIO2_2));
    let (y2, y2e) = two_sum(y1, -(kd * PIO2_3));
    let lo = y1e + y2e - kd * PIO2_4;
    let (yh, yl) = fast_two_sum(y2, lo);
    ((kd as i64 & 3) as u32, (yh, yl), d(0x37f0_0000_0000_0000)) // 2^-128
}

/// (sin y, cos y) for |y| <= ~0.8 (dd in, dd out), absolute error ~2^-80.
#[inline(always)]
fn sin_cos_core<A: Arith>(y: (f64, f64)) -> ((f64, f64), (f64, f64)) {
    let neg = y.0 < 0.0;
    let (yh, yl) = if neg { (-y.0, -y.1) } else { y };
    let jf = (yh * 64.0 + SHIFT) - SHIFT;
    let j = jf as usize;
    let a = jf * 0.015625;
    let bh = yh - a; // exact
    let (bh, bl) = two_sum(bh, yl);
    let (q, qe) = A::two_prod(bh, bh);
    // cb = cos b - 1 = -q/2 + [ -qe/2 - bh*bl + q^2 (1/24 - q/720 + q^2/40320) ]
    let cb_lo = A::mla(
        q * q,
        A::mla(q, A::mla(q, 1.0 / 40320.0, -1.0 / 720.0), 1.0 / 24.0),
        -(0.5 * qe + bh * bl),
    );
    let cb_hi = -0.5 * q;
    // sb = sin b - b = -b^3/6 (dd) + bh q^2 (1/120 - q/5040 + q^2/362880)
    let (sb_hi, sb_e) = cube_times::<A>(bh, (-SIXTH.0, -SIXTH.1));
    let sb_lo = sb_e + (bh * (q * q)) * A::mla(q, A::mla(q, 1.0 / 362880.0, -1.0 / 5040.0), 1.0 / 120.0);
    let (s_hi, s_lo) = SIN_T[j];
    let (c_hi, c_lo) = COS_T[j];
    // sin y = S + S cb + C b + C sb
    let (u1, u1e) = A::two_prod(s_hi, cb_hi);
    let (v1, v1e) = A::two_prod(c_hi, bh);
    let (w1, w1e) = A::two_prod(c_hi, sb_hi);
    let (t, te) = two_sum(s_hi, v1);
    let (t2, te2) = two_sum(t, u1);
    let (t3, te3) = two_sum(t2, w1);
    let rest =
        s_lo + u1e + v1e + w1e + c_hi * bl + c_lo * bh + s_hi * cb_lo + s_lo * cb_hi + c_hi * sb_lo + c_lo * sb_hi;
    let sn = fast_two_sum(t3, te + te2 + te3 + rest);
    // cos y = C + C cb - S b - S sb
    let (u2, u2e) = A::two_prod(c_hi, cb_hi);
    let (v2, v2e) = A::two_prod(s_hi, bh);
    let (w2, w2e) = A::two_prod(s_hi, sb_hi);
    let (k, ke) = two_sum(c_hi, -v2);
    let (k2, ke2) = two_sum(k, u2);
    let (k3, ke3) = two_sum(k2, -w2);
    let rest2 =
        c_lo + u2e - v2e - w2e - s_hi * bl - s_lo * bh + c_hi * cb_lo + c_lo * cb_hi - s_hi * sb_lo - s_lo * sb_hi;
    let cs = fast_two_sum(k3, ke + ke2 + ke3 + rest2);
    let sn = if neg { (-sn.0, -sn.1) } else { sn };
    (sn, cs)
}

#[inline(always)]
fn trig_eps(yabs_err: f64, y: f64, r: f64) -> f64 {
    // relative error bound of the result: core ~2^-78 relative, plus the propagated reduction error
    d(0x3b50_0000_0000_0000) + 2.0 * yabs_err / y.abs().min(r.abs()).max(d(0x0010_0000_0000_0000))
}

/// |x| < 2^20 (finite), |x| >= 2^-26.
#[inline(always)]
pub fn sin<A: Arith>(x: f64) -> Option<f64> {
    let (q, y, err) = reduce::<A>(x);
    let (s, c) = sin_cos_core::<A>(y);
    let r = match q {
        0 => s,
        1 => c,
        2 => (-s.0, -s.1),
        _ => (-c.0, -c.1),
    };
    round_test(r.0, r.1, trig_eps(err, y.0, r.0))
}

#[inline(always)]
pub fn cos<A: Arith>(x: f64) -> Option<f64> {
    let (q, y, err) = reduce::<A>(x);
    let (s, c) = sin_cos_core::<A>(y);
    let r = match q {
        0 => c,
        1 => (-s.0, -s.1),
        2 => (-c.0, -c.1),
        _ => s,
    };
    round_test(r.0, r.1, trig_eps(err, y.0, r.0))
}

#[inline(always)]
pub fn tan<A: Arith>(x: f64) -> Option<f64> {
    let (q, y, err) = reduce::<A>(x);
    let (s, c) = sin_cos_core::<A>(y);
    let r = if q & 1 == 0 {
        dd_div::<A>(s, c)
    } else {
        let t = dd_div::<A>(c, s);
        (-t.0, -t.1)
    };
    round_test(r.0, r.1, trig_eps(err, y.0, y.0) + d(0x3b50_0000_0000_0000))
}

// ------------------------------------------------------------------------------------------------ atan family

/// atan(t) for 0 <= t <= 1 (dd), relative error < 2^-71.
#[inline(always)]
fn atan_core<A: Arith>(t: (f64, f64)) -> (f64, f64) {
    let jf = (t.0 * 64.0 + SHIFT) - SHIFT;
    let j = jf as usize;
    let c = jf * 0.015625;
    let (nh, nl) = if j == 0 { t } else { fast_two_sum(t.0 - c, t.1) };
    let dd_ = if j == 0 {
        (nh, nl)
    } else {
        let (p, pe) = A::two_prod(t.0, c);
        let (s, se) = fast_two_sum(1.0, p);
        let den = fast_two_sum(s, se + pe + t.1 * c);
        dd_div::<A>((nh, nl), den)
    };
    let (dh, dl) = dd_;
    let z = dh * dh;
    // atan(d) = d - d^3/3 (dd) + d^5 (1/5 - z/7 + z^2/9 - z^3/11)
    let (c3, c3e) = cube_times::<A>(dh, (-THIRD.0, -THIRD.1));
    let poly = A::mla(z, A::mla(z, A::mla(z, -1.0 / 11.0, 1.0 / 9.0), -1.0 / 7.0), 0.2);
    let (h, l) = two_sum(dh, c3);
    let at = fast_two_sum(h, l + dl + c3e + (dh * (z * z)) * poly);
    if j == 0 {
        at
    } else {
        dd_add(ATAN_T[j], at)
    }
}

const EPS_ATAN: u64 = 0x3b50_0000_0000_0000; // 2^-74

/// 2^-26 <= |x| < 1.
#[inline(always)]
pub fn asin<A: Arith>(x: f64) -> Option<f64> {
    let ax = x.abs();
    let w = if ax >= 0.5 {
        let (s, se) = two_sum(1.0, ax);
        dd_mul_d::<A>((s, se), 1.0 - ax)
    } else {
        let (q, qe) = A::two_prod(ax, ax);
        let (w, we) = two_sum(1.0, -q);
        fast_two_sum(w, we - qe)
    };
    let sw = dd_sqrt::<A>(w); // cos(asin x)
    let r = if ax <= sw.0 {
        atan_core::<A>(dd_div::<A>((ax, 0.0), sw))
    } else {
        let a = atan_core::<A>(dd_div::<A>(sw, (ax, 0.0)));
        dd_add((PI_2_HI, PI_2_LO), (-a.0, -a.1))
    };
    let r = if x < 0.0 { (-r.0, -r.1) } else { r };
    round_test(r.0, r.1, d(EPS_ATAN))
}

/// |x| < 1.
#[inline(always)]
pub fn acos<A: Arith>(x: f64) -> Option<f64> {
    let ax = x.abs();
    let r = if ax <= 0.5 {
        let (q, qe) = A::two_prod(ax, ax);
        let (w, we) = two_sum(1.0, -q);
        let sw = dd_sqrt::<A>(fast_two_sum(w, we - qe));
        let a = atan_core::<A>(dd_div::<A>((ax, 0.0), sw)); // asin |x|
        let a = if x < 0.0 { (-a.0, -a.1) } else { a };
        dd_add((PI_2_HI, PI_2_LO), (-a.0, -a.1))
    } else {
        // 2 atan(sqrt((1 - ax) / (1 + ax)))
        let num = 1.0 - ax; // exact
        let den = two_sum(1.0, ax);
        let u = dd_sqrt::<A>(dd_div::<A>((num, 0.0), den));
        let a = atan_core::<A>(u);
        let a2 = (2.0 * a.0, 2.0 * a.1);
        if x < 0.0 {
            dd_add((PI_HI, PI_LO), (-a2.0, -a2.1))
        } else {
            a2
        }
    };
    round_test(r.0, r.1, d(EPS_ATAN))
}

// ------------------------------------------------------------------------------------------------ cbrt

/// x finite non-zero; y0 = a cbrt approximation within a few ulps.
#[inline(always)]
pub fn cbrt<A: Arith>(x: f64, y0: f64) -> Option<f64> {
    let (sx, scale) = if x.abs() < d(0x0350_0000_0000_0000) {
        (x * d(0x4350_0000_0000_0000), d(0x3ed0_0000_0000_0000)) // x * 2^54, result * 2^-18
    } else if x.abs() > d(0x7c90_0000_0000_0000) {
        (x * d(0x3c90_0000_0000_0000), d(0x4110_0000_0000_0000)) // x * 2^-54, result * 2^18
    } else {
        (x, 1.0)
    };
    let y0 = y0 / scale;
    let (q, qe) = A::two_prod(y0, y0);
    let (p, pe) = A::two_prod(q, y0);
    let pe = pe + qe * y0;
    let num = (p - sx) + pe;
    let delta = num / (3.0 * q);
    let (h, l) = fast_two_sum(y0, -delta);
    let r = round_test(h, l, d(0x3a50_0000_0000_0000))?; // 2^-90
    Some(r * scale)
}

// ------------------------------------------------------------------------------------------------ sinh, cosh, tanh

/// sinh(a) for 0 < a < 2^-5. Relative error ~2^-78.
#[inline(always)]
fn sinh_small<A: Arith>(a: f64) -> (f64, f64) {
    // a + a^3/6 + a^5 (1/120 + a^2/5040 + a^4/362880)
    let (c3, c3e) = cube_times::<A>(a, SIXTH);
    let q = a * a;
    let c = A::mla(q, A::mla(q, 1.0 / 362880.0, 1.0 / 5040.0), 1.0 / 120.0);
    let (h, l) = fast_two_sum(a, c3);
    fast_two_sum(h, l + (c3e + q * q * a * c))
}

/// cosh(a) for 0 < a < 2^-5. Relative error ~2^-76.
#[inline(always)]
fn cosh_small<A: Arith>(a: f64) -> (f64, f64) {
    // 1 + a^2/2 + a^4 (1/24 + a^2/720 + a^4/40320)
    let (q, qe) = A::two_prod(a, a);
    let c = A::mla(q, A::mla(q, 1.0 / 40320.0, 1.0 / 720.0), 1.0 / 24.0);
    let (h, l) = fast_two_sum(1.0, 0.5 * q);
    fast_two_sum(h, l + (0.5 * qe + q * q * c))
}

/// For 2^-5 <= a < 711: (m, e, f) with exp(a) = 2^m * e and exp(-a) = 2^m * f. Absolute errors ~2^-79.
#[inline(always)]
fn exp_pair<A: Arith>(a: f64) -> (i64, (f64, f64), (f64, f64)) {
    let (m, t, p) = exp_core::<A>(a);
    let e = exp_assemble::<A>(t, p);
    if m > 60 {
        return (m, e, (0.0, 0.0)); // exp(-a) < 2^-120 exp(a)
    }
    let f = dd_div::<A>((1.0, 0.0), e);
    let s = pow2(-2 * m);
    (m, e, (f.0 * s, f.1 * s))
}

const HYP_EPS: f64 = f64::from_bits(0x3b70_0000_0000_0000); // 2^-72

/// 2^-27 <= a <= the overflow bound 710.4758600739439.
#[inline(always)]
pub fn sinh<A: Arith>(a: f64) -> Option<f64> {
    if a < 0.03125 {
        let (h, l) = sinh_small::<A>(a);
        return round_test(h, l, HYP_EPS);
    }
    let (m, e, f) = exp_pair::<A>(a);
    let (h, l) = dd_add(e, (-f.0, -f.1));
    Some(round_test(h, l, HYP_EPS)? * 2.0 * pow2(m - 2)) // 2^(m-1) can be 2^1024
}

/// 2^-27 <= a <= the overflow bound 710.4758600739439.
#[inline(always)]
pub fn cosh<A: Arith>(a: f64) -> Option<f64> {
    if a < 0.03125 {
        let (h, l) = cosh_small::<A>(a);
        return round_test(h, l, HYP_EPS);
    }
    let (m, e, f) = exp_pair::<A>(a);
    let (h, l) = dd_add(e, f);
    Some(round_test(h, l, HYP_EPS)? * 2.0 * pow2(m - 2))
}

/// 2^-27 <= a < 22.
#[inline(always)]
pub fn tanh<A: Arith>(a: f64) -> Option<f64> {
    let (s, c) = if a < 0.03125 {
        (sinh_small::<A>(a), cosh_small::<A>(a))
    } else {
        let (_, e, f) = exp_pair::<A>(a);
        (dd_add(e, (-f.0, -f.1)), dd_add(e, f))
    };
    let (h, l) = dd_div::<A>(s, c);
    round_test(h, l, HYP_EPS)
}
