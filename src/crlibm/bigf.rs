//! Exact fallback: binary floating point with a 512-bit mantissa, truncating arithmetic.
//!
//! Every function here returns its result with a relative error far below 2^-400. Rounding that to a double gives
//! the correctly rounded result unless the true value lies within 2^-400 of a rounding boundary (a midpoint
//! between two doubles); for exp/log/trig/atan/cbrt of a double that never happens (no transcendental value is a
//! midpoint, the known worst cases are ~2^-120 away, and exact algebraic cases such as cbrt(27) or log2(8) land on
//! doubles, not on midpoints). `to_f64` reports a suspiciously close midpoint so that tests would catch it.

pub const L: usize = 8;
const W: usize = L + 1; // working width with one guard limb

/// value = (-1)^neg * M * 2^(e - 64L), M = sum m[i] 2^(64 i); normalized: top bit of m[L-1] set (or M = 0).
#[derive(Clone, Copy, Debug)]
pub struct BF {
    pub neg: bool,
    pub e: i64,
    pub m: [u64; L],
}

#[inline]
fn shl_w<const N: usize>(a: &mut [u64; N], s: u32) {
    // shift left by s bits (s < 64 * N)
    let limbs = (s / 64) as usize;
    let bits = s % 64;
    if limbs > 0 {
        for i in (0..N).rev() {
            a[i] = if i >= limbs { a[i - limbs] } else { 0 };
        }
    }
    if bits > 0 {
        for i in (0..N).rev() {
            let lo = if i > 0 { a[i - 1] >> (64 - bits) } else { 0 };
            a[i] = (a[i] << bits) | lo;
        }
    }
}

#[inline]
fn shr_w<const N: usize>(a: &mut [u64; N], s: u64) {
    if s >= 64 * N as u64 {
        *a = [0; N];
        return;
    }
    let limbs = (s / 64) as usize;
    let bits = (s % 64) as u32;
    if limbs > 0 {
        for i in 0..N {
            a[i] = if i + limbs < N { a[i + limbs] } else { 0 };
        }
    }
    if bits > 0 {
        for i in 0..N {
            let hi = if i + 1 < N { a[i + 1] << (64 - bits) } else { 0 };
            a[i] = (a[i] >> bits) | hi;
        }
    }
}

#[inline]
fn lz_w<const N: usize>(a: &[u64; N]) -> u32 {
    let mut n = 0;
    for i in (0..N).rev() {
        if a[i] == 0 {
            n += 64;
        } else {
            return n + a[i].leading_zeros();
        }
    }
    n
}

impl BF {
    pub const ZERO: BF = BF {
        neg: false,
        e: 0,
        m: [0; L],
    };

    #[inline]
    pub fn is_zero(&self) -> bool {
        self.m[L - 1] == 0
    }

    /// Build from a W-limb magnitude (value = A * 2^(e - 64W)), normalizing and truncating to L limbs.
    fn from_w(neg: bool, e: i64, mut a: [u64; W]) -> BF {
        let lz = lz_w(&a);
        if lz as usize >= 64 * W {
            return BF::ZERO;
        }
        shl_w(&mut a, lz);
        let mut m = [0u64; L];
        m.copy_from_slice(&a[1..]);
        BF {
            neg,
            e: e - lz as i64,
            m,
        }
    }

    pub fn from_f64(x: f64) -> BF {
        if x == 0.0 {
            return BF::ZERO;
        }
        let b = x.to_bits();
        let ex = ((b >> 52) & 0x7ff) as i64;
        let fr = b & 0x000f_ffff_ffff_ffff;
        let (mant, e2) = if ex == 0 {
            (fr, -1074)
        } else {
            (fr | (1u64 << 52), ex - 1075)
        };
        let lz = mant.leading_zeros();
        let mut m = [0u64; L];
        m[L - 1] = mant << lz;
        BF {
            neg: b >> 63 != 0,
            e: e2 + 64 - lz as i64,
            m,
        }
    }

    pub fn from_i64(k: i64) -> BF {
        if k == 0 {
            return BF::ZERO;
        }
        let u = k.unsigned_abs();
        let lz = u.leading_zeros();
        let mut m = [0u64; L];
        m[L - 1] = u << lz;
        BF {
            neg: k < 0,
            e: 64 - lz as i64,
            m,
        }
    }

    #[inline]
    pub fn neg(mut self) -> BF {
        if !self.is_zero() {
            self.neg = !self.neg;
        }
        self
    }
    #[inline]
    pub fn abs(mut self) -> BF {
        self.neg = false;
        self
    }
    #[inline]
    pub fn ldexp(mut self, k: i64) -> BF {
        if !self.is_zero() {
            self.e += k;
        }
        self
    }

    /// Compare magnitudes.
    fn cmp_mag(&self, o: &BF) -> std::cmp::Ordering {
        use std::cmp::Ordering::*;
        match (self.is_zero(), o.is_zero()) {
            (true, true) => return Equal,
            (true, false) => return Less,
            (false, true) => return Greater,
            _ => {}
        }
        if self.e != o.e {
            return self.e.cmp(&o.e);
        }
        for i in (0..L).rev() {
            if self.m[i] != o.m[i] {
                return self.m[i].cmp(&o.m[i]);
            }
        }
        Equal
    }

    pub fn add(&self, o: &BF) -> BF {
        if self.is_zero() {
            return *o;
        }
        if o.is_zero() {
            return *self;
        }
        let (a, b) = if self.cmp_mag(o) == std::cmp::Ordering::Less {
            (o, self)
        } else {
            (self, o)
        };
        let mut wa = [0u64; W];
        wa[1..].copy_from_slice(&a.m);
        let mut wb = [0u64; W];
        wb[1..].copy_from_slice(&b.m);
        shr_w(&mut wb, (a.e - b.e) as u64);
        if a.neg == b.neg {
            // add with carry; make room by shifting both right one bit
            shr_w(&mut wa, 1);
            shr_w(&mut wb, 1);
            let mut c = 0u64;
            for i in 0..W {
                let (s1, o1) = wa[i].overflowing_add(wb[i]);
                let (s2, o2) = s1.overflowing_add(c);
                wa[i] = s2;
                c = (o1 as u64) + (o2 as u64);
            }
            BF::from_w(a.neg, a.e + 1, wa)
        } else {
            let mut br = 0u64;
            for i in 0..W {
                let (s1, o1) = wa[i].overflowing_sub(wb[i]);
                let (s2, o2) = s1.overflowing_sub(br);
                wa[i] = s2;
                br = (o1 as u64) + (o2 as u64);
            }
            BF::from_w(a.neg, a.e, wa)
        }
    }

    #[inline]
    pub fn sub(&self, o: &BF) -> BF {
        self.add(&o.neg())
    }

    pub fn mul(&self, o: &BF) -> BF {
        if self.is_zero() || o.is_zero() {
            return BF::ZERO;
        }
        let mut p = [0u64; 2 * L];
        for i in 0..L {
            let mut c: u128 = 0;
            let ai = self.m[i] as u128;
            for j in 0..L {
                let t = ai * (o.m[j] as u128) + (p[i + j] as u128) + c;
                p[i + j] = t as u64;
                c = t >> 64;
            }
            p[i + L] = c as u64;
        }
        let mut w = [0u64; W];
        w.copy_from_slice(&p[L - 1..]);
        BF::from_w(self.neg != o.neg, self.e + o.e, w)
    }

    pub fn mul_u64(&self, k: u64) -> BF {
        if self.is_zero() || k == 0 {
            return BF::ZERO;
        }
        let mut w = [0u64; W];
        let mut c: u128 = 0;
        for i in 0..L {
            let t = (self.m[i] as u128) * (k as u128) + c;
            w[i] = t as u64;
            c = t >> 64;
        }
        w[L] = c as u64;
        BF::from_w(self.neg, self.e + 64, w)
    }

    pub fn div_u64(&self, k: u64) -> BF {
        if self.is_zero() {
            return BF::ZERO;
        }
        let mut w = [0u64; W];
        let mut r: u128 = 0;
        for i in (0..L).rev() {
            let cur = (r << 64) | self.m[i] as u128;
            w[i + 1] = (cur / k as u128) as u64;
            r = cur % k as u128;
        }
        w[0] = ((r << 64) / k as u128) as u64;
        BF::from_w(self.neg, self.e, w)
    }

    /// Rough value as (mantissa in [0.5, 1), exponent): self ~ f * 2^e.
    fn approx(&self) -> (f64, i64) {
        let top = self.m[L - 1] >> 11; // 53 bits
        let f = top as f64 / 9007199254740992.0; // [0.5, 1)
        (if self.neg { -f } else { f }, self.e)
    }

    pub fn to_f64_approx(&self) -> f64 {
        if self.is_zero() {
            return 0.0;
        }
        let (f, e) = self.approx();
        if e > 1100 {
            return f * f64::INFINITY;
        }
        if e < -1100 {
            return f * 0.0;
        }
        f * 2f64.powi(e as i32)
    }

    pub fn recip(&self) -> BF {
        let (f, e) = self.approx();
        let mut x = BF::from_f64(1.0 / f).ldexp(-e);
        let one = BF::from_i64(1);
        for _ in 0..4 {
            let t = one.sub(&self.mul(&x));
            x = x.add(&x.mul(&t));
        }
        x
    }

    pub fn div(&self, o: &BF) -> BF {
        let r = o.recip();
        let q = self.mul(&r);
        // one correction step: q += r (a - q b)
        q.add(&r.mul(&self.sub(&q.mul(o))))
    }

    /// sqrt for non-negative values.
    pub fn sqrt(&self) -> BF {
        if self.is_zero() {
            return BF::ZERO;
        }
        let (f, e) = self.approx();
        // self = f * 2^e; make the exponent even
        let (f, e) = if e % 2 != 0 { (f * 2.0, e - 1) } else { (f, e) };
        let mut r = BF::from_f64(1.0 / f.sqrt()).ldexp(-e / 2);
        let one = BF::from_i64(1);
        for _ in 0..4 {
            let t = one.sub(&self.mul(&r.mul(&r)));
            r = r.add(&r.mul(&t).ldexp(-1));
        }
        let s = self.mul(&r);
        s.add(&r.mul(&self.sub(&s.mul(&s))).ldexp(-1))
    }

    /// Round to the nearest double (ties to even). Returns (value, suspicious) where `suspicious` flags an
    /// approximation within ~2^-440 (relative) of a rounding boundary.
    pub fn to_f64_checked(&self) -> (f64, bool) {
        if self.is_zero() {
            return (if self.neg { -0.0 } else { 0.0 }, false);
        }
        let sign = (self.neg as u64) << 63;
        let big_e = self.e - 1; // value in [2^E, 2^(E+1))
        if big_e > 1023 {
            return (f64::from_bits(sign | 0x7ff0_0000_0000_0000), false);
        }
        let p: i64 = if big_e >= -1022 { 53 } else { 53 - (-1022 - big_e) };
        let total = 64 * L as i64;
        if p < 0 {
            return (f64::from_bits(sign), false);
        }
        // q = top p bits, then the rounding bit and the rest
        let bit = |i: i64| -> u64 {
            // bit i counted from the top (0 = MSB)
            if i < 0 || i >= total {
                return 0;
            }
            let pos = total - 1 - i;
            (self.m[(pos / 64) as usize] >> (pos % 64)) & 1
        };
        let mut q: u64 = 0;
        for i in 0..p {
            q = (q << 1) | bit(i);
        }
        let rb = bit(p);
        // sticky / suspicion: the bits after the rounding bit
        let mut all_zero = true;
        let mut all_one = true;
        let probe_end = (p + 1 + 440).min(total);
        for i in p + 1..probe_end {
            if bit(i) == 1 {
                all_zero = false;
            } else {
                all_one = false;
            }
            if !all_zero && !all_one {
                break;
            }
        }
        let mut rest_nonzero = !all_zero;
        if all_zero {
            for i in probe_end..total {
                if bit(i) == 1 {
                    rest_nonzero = true;
                    break;
                }
            }
        }
        let suspicious = (rb == 1 && all_zero) || (rb == 0 && all_one);
        if rb == 1 && (rest_nonzero || (q & 1) == 1) {
            q += 1;
        }
        let bits = if big_e >= -1022 {
            let mut be = big_e + 1023;
            if q == 1u64 << 53 {
                q >>= 1;
                be += 1;
            }
            if be >= 2047 {
                0x7ff0_0000_0000_0000
            } else {
                ((be as u64) << 52) | (q & 0x000f_ffff_ffff_ffff)
            }
        } else {
            q // subnormal; q == 2^52 becomes the smallest normal
        };
        (f64::from_bits(sign | bits), suspicious)
    }

    #[inline]
    pub fn to_f64(&self) -> f64 {
        self.to_f64_checked().0
    }
}

// ------------------------------------------------------------------------------------------------ constants

fn atan_inv_series(k: u64) -> BF {
    // atan(1/k) = sum (-1)^n / ((2n+1) k^(2n+1))
    let k2 = k * k;
    let mut term = BF::from_i64(1).div_u64(k); // 1/k^(2n+1)
    let mut sum = term;
    let mut n = 1u64;
    loop {
        term = term.div_u64(k2);
        if term.is_zero() || term.e < sum.e - 64 * L as i64 - 8 {
            break;
        }
        let t = term.div_u64(2 * n + 1);
        sum = if n % 2 == 1 { sum.sub(&t) } else { sum.add(&t) };
        n += 1;
    }
    sum
}

fn atanh_inv_series(k: u64) -> BF {
    // atanh(1/k) = sum 1 / ((2n+1) k^(2n+1))
    let k2 = k * k;
    let mut term = BF::from_i64(1).div_u64(k);
    let mut sum = term;
    let mut n = 1u64;
    loop {
        term = term.div_u64(k2);
        if term.is_zero() || term.e < sum.e - 64 * L as i64 - 8 {
            break;
        }
        sum = sum.add(&term.div_u64(2 * n + 1));
        n += 1;
    }
    sum
}

pub struct Consts {
    pub pi: BF,
    pub pi_2: BF,
    pub ln2: BF,
    pub ln10: BF,
}

pub fn consts() -> &'static Consts {
    static C: std::sync::OnceLock<Consts> = std::sync::OnceLock::new();
    C.get_or_init(|| {
        // Machin: pi = 16 atan(1/5) - 4 atan(1/239)
        let pi = atan_inv_series(5).mul_u64(16).sub(&atan_inv_series(239).mul_u64(4));
        // ln2 = 2 atanh(1/3); ln10 = 3 ln2 + ln(5/4) = 3 ln2 + 2 atanh(1/9)
        let ln2 = atanh_inv_series(3).ldexp(1);
        let ln10 = ln2.mul_u64(3).add(&atanh_inv_series(9).ldexp(1));
        Consts {
            pi,
            pi_2: pi.ldexp(-1),
            ln2,
            ln10,
        }
    })
}

// ------------------------------------------------------------------------------------------------ functions

const PREC: i64 = 64 * L as i64;

/// exp(x) for |x| < ~2^20 (callers handle overflow/underflow ranges).
pub fn exp(x: &BF) -> BF {
    if x.is_zero() {
        return BF::from_i64(1);
    }
    let c = consts();
    let k = (x.to_f64_approx() / std::f64::consts::LN_2).round() as i64;
    let r = x.sub(&c.ln2.mul(&BF::from_i64(k)));
    const S: i64 = 40;
    let a = r.ldexp(-S);
    // Taylor
    let mut term = BF::from_i64(1);
    let mut sum = term;
    let mut n = 1u64;
    loop {
        term = term.mul(&a).div_u64(n);
        if term.is_zero() || term.e < sum.e - PREC - 8 {
            break;
        }
        sum = sum.add(&term);
        n += 1;
    }
    for _ in 0..S {
        sum = sum.mul(&sum);
    }
    sum.ldexp(k)
}

/// exp(x) - 1 with relative precision.
pub fn expm1(x: &BF) -> BF {
    if x.is_zero() {
        return BF::ZERO;
    }
    if x.e <= -8 {
        let mut term = *x;
        let mut sum = term;
        let mut n = 2u64;
        loop {
            term = term.mul(x).div_u64(n);
            if term.is_zero() || term.e < sum.e - PREC - 8 {
                break;
            }
            sum = sum.add(&term);
            n += 1;
        }
        sum
    } else {
        exp(x).sub(&BF::from_i64(1))
    }
}

/// ln(x) for x > 0.
pub fn ln(x: &BF) -> BF {
    let c = consts();
    // x = m * 2^k with m in [0.75, 1.5)
    let mut m = *x;
    let mut k = m.e;
    m.e = 0; // m in [0.5, 1)
    if m.m[L - 1] < 0xC000_0000_0000_0000 {
        m.e = 1; // [1, 1.5)
        k -= 1;
    }
    let one = BF::from_i64(1);
    let d = m.sub(&one);
    let lnm = if d.is_zero() {
        BF::ZERO
    } else if d.e <= -6 {
        // ln(1+d) = 2 atanh(d / (2 + d))
        let s = d.div(&d.add(&BF::from_i64(2)));
        let s2 = s.mul(&s);
        let mut term = s;
        let mut sum = s;
        let mut n = 1u64;
        loop {
            term = term.mul(&s2);
            if term.is_zero() || term.e < sum.e - PREC - 8 {
                break;
            }
            sum = sum.add(&term.div_u64(2 * n + 1));
            n += 1;
        }
        sum.ldexp(1)
    } else {
        // Newton on exp: y += m exp(-y) - 1
        let mf = m.to_f64_approx();
        let mut y = BF::from_f64(mf.ln());
        for _ in 0..4 {
            let t = m.mul(&exp(&y.neg())).sub(&one);
            y = y.add(&t);
        }
        y
    };
    if k == 0 {
        lnm
    } else {
        c.ln2.mul(&BF::from_i64(k)).add(&lnm)
    }
}

/// ln(1 + x) for x > -1 (x a double, so 1 + x is exact in BF unless |x| is tiny).
pub fn ln1p(x: f64) -> BF {
    let bx = BF::from_f64(x);
    if x.abs() < 0.0078125 {
        let s = bx.div(&bx.add(&BF::from_i64(2)));
        let s2 = s.mul(&s);
        let mut term = s;
        let mut sum = s;
        let mut n = 1u64;
        loop {
            term = term.mul(&s2);
            if term.is_zero() || term.e < sum.e - PREC - 8 {
                break;
            }
            sum = sum.add(&term.div_u64(2 * n + 1));
            n += 1;
        }
        sum.ldexp(1)
    } else {
        ln(&bx.add(&BF::from_i64(1)))
    }
}

/// x mod pi/2 for a finite double: returns (quadrant mod 4, y) with |y| <= ~pi/4, x = (4j + q) pi/2 + y.
pub fn rem_pio2(x: f64) -> (u32, BF) {
    let c = consts();
    if x.abs() <= 0.785 {
        return (0, BF::from_f64(x));
    }
    let neg = x < 0.0;
    let b = x.abs().to_bits();
    let ex = ((b >> 52) & 0x7ff) as i64;
    let mant = (b & 0x000f_ffff_ffff_ffff) | (1u64 << 52); // x normal here
    let e2 = ex - 1075; // |x| = mant * 2^e2
                        // |x| * 2/pi = mant * sum_{i>=1} b_i 2^(e2 - i); terms with i <= e2 - 2 are multiples of 4
    const K: i64 = 576; // window of 2/pi bits
    let i0 = (e2 - 1).max(1);
    let tbit = |i: i64| -> u64 {
        // bit i (1-based) of 2/pi from the 24-bit chunk table
        let idx = ((i - 1) / 24) as usize;
        let off = (i - 1) % 24;
        ((crate::fdlibm::TWO_OVER_PI[idx] as u64) >> (23 - off)) & 1
    };
    // T = bits i0 .. i0+K-1 as an integer (MSB first), 9 limbs
    const TL: usize = (K / 64) as usize;
    let mut t = [0u64; TL];
    for j in 0..K {
        if tbit(i0 + j) == 1 {
            let pos = K - 1 - j;
            t[(pos / 64) as usize] |= 1u64 << (pos % 64);
        }
    }
    // F = mant * T  (TL + 1 limbs)
    let mut f = [0u64; TL + 1];
    let mut carry: u128 = 0;
    for i in 0..TL {
        let v = (t[i] as u128) * (mant as u128) + carry;
        f[i] = v as u64;
        carry = v >> 64;
    }
    f[TL] = carry as u64;
    // value = F * 2^(e2 - i0 - K + 1); fractional bits s
    let s = K + i0 - 1 - e2; // >= K - 2
                             // integer part mod 4: bits s, s+1
    let getbit = |a: &[u64; TL + 1], p: i64| -> u64 {
        if p < 0 || p >= 64 * (TL as i64 + 1) {
            0
        } else {
            (a[(p / 64) as usize] >> (p % 64)) & 1
        }
    };
    let mut q = (getbit(&f, s) | (getbit(&f, s + 1) << 1)) as u32;
    // fraction = F mod 2^s, as BF: take bits s-1 .. down
    let mut frac = f;
    // clear bits >= s
    for p in s..64 * (TL as i64 + 1) {
        frac[(p / 64) as usize] &= !(1u64 << (p % 64));
    }
    // shift so that bit s-1 lands at the top of a W-limb array (value = frac * 2^-s)
    let mut w = [0u64; W];
    // place frac (TL+1 = 10 limbs) bits [s-64W, s) into w
    let lo_bit = s - 64 * W as i64; // may be negative
    for p in 0..64 * W as i64 {
        let src = lo_bit + p;
        if src >= 0 && getbit(&frac, src) == 1 {
            w[(p / 64) as usize] |= 1u64 << (p % 64);
        }
    }
    let mut y = BF::from_w(false, 0, w); // value in [0, 1)
    let half = BF::from_f64(0.5);
    if y.cmp_mag(&half) != std::cmp::Ordering::Less {
        y = y.sub(&BF::from_i64(1));
        q = (q + 1) & 3;
    }
    let mut y = y.mul(&c.pi_2);
    if neg {
        y = y.neg();
        q = (4 - q) & 3;
    }
    (q, y)
}

/// (sin y, cos y) for |y| <= ~pi/4.
pub fn sin_cos(y: &BF) -> (BF, BF) {
    if y.is_zero() {
        return (BF::ZERO, BF::from_i64(1));
    }
    const S: i64 = 24;
    let a = y.ldexp(-S);
    let a2 = a.mul(&a);
    // sin a
    let mut term = a;
    let mut sn = a;
    let mut n = 1u64;
    loop {
        term = term.mul(&a2).div_u64((2 * n) * (2 * n + 1));
        if term.is_zero() || term.e < sn.e - PREC - 8 {
            break;
        }
        sn = if n % 2 == 1 { sn.sub(&term) } else { sn.add(&term) };
        n += 1;
    }
    // 1 - cos a  (= a^2/2 - a^4/24 + ...)
    let mut term = a2.ldexp(-1);
    let mut omc = term;
    let mut n = 2u64;
    loop {
        term = term.mul(&a2).div_u64((2 * n - 1) * (2 * n));
        if term.is_zero() || term.e < omc.e - PREC - 8 {
            break;
        }
        omc = if n % 2 == 0 { omc.sub(&term) } else { omc.add(&term) };
        n += 1;
    }
    let one = BF::from_i64(1);
    let mut cs = one.sub(&omc);
    for _ in 0..S {
        let s2 = sn.mul(&cs).ldexp(1);
        cs = one.sub(&sn.mul(&sn).ldexp(1));
        sn = s2;
    }
    (sn, cs)
}

/// atan(t) for any finite t.
pub fn atan(t: &BF) -> BF {
    if t.is_zero() {
        return BF::ZERO;
    }
    let c = consts();
    let one = BF::from_i64(1);
    if t.abs().cmp_mag(&one) == std::cmp::Ordering::Greater {
        let r = c.pi_2.sub(&atan(&one.div(&t.abs())));
        return if t.neg { r.neg() } else { r };
    }
    let mut u = t.abs();
    const H: i64 = 3;
    for _ in 0..H {
        u = u.div(&one.add(&one.add(&u.mul(&u)).sqrt()));
    }
    let u2 = u.mul(&u);
    let mut term = u;
    let mut sum = u;
    let mut n = 1u64;
    loop {
        term = term.mul(&u2);
        if term.is_zero() || term.e < sum.e - PREC - 8 {
            break;
        }
        let tt = term.div_u64(2 * n + 1);
        sum = if n % 2 == 1 { sum.sub(&tt) } else { sum.add(&tt) };
        n += 1;
    }
    let r = sum.ldexp(H);
    if t.neg {
        r.neg()
    } else {
        r
    }
}

/// cbrt for a finite non-zero double.
pub fn cbrt(x: f64) -> BF {
    let bx = BF::from_f64(x);
    let mut y = BF::from_f64(x.abs().powf(1.0 / 3.0).copysign(x));
    if x.abs() < 1e-300 || x.abs() > 1e300 {
        // seed via exponent split
        let (f, e) = bx.approx();
        let r = e.rem_euclid(3);
        let seed = (f * 2f64.powi(r as i32)).abs().powf(1.0 / 3.0).copysign(x);
        y = BF::from_f64(seed).ldexp((e - r) / 3);
    }
    for _ in 0..5 {
        // y -= (y^3 - x) / (3 y^2)
        let y2 = y.mul(&y);
        let num = y2.mul(&y).sub(&bx);
        y = y.sub(&num.div(&y2.mul_u64(3)));
    }
    y
}
