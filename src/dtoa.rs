//! Number -> string as V8 does it: `String(x)` (shortest round-trip digits, ECMAScript Number::toString layout) and
//! `x.toFixed(d)` (exact binary value rounded half-up on the magnitude to d decimals).

use std::fmt::Write as _;

/// `String(x)` / `Number.prototype.toString()` (radix 10).
pub fn to_js_string(x: f64) -> String {
    if x.is_nan() {
        return "NaN".to_string();
    }
    if x == 0.0 {
        return "0".to_string(); // also -0
    }
    if x.is_infinite() {
        return if x > 0.0 {
            "Infinity".to_string()
        } else {
            "-Infinity".to_string()
        };
    }
    // Fast path: integers below 2^53 print as plain integers (k <= n <= 21 case).
    let ax = x.abs();
    if ax < 9007199254740992.0 && (ax as u64) as f64 == ax {
        let mut s = String::with_capacity(17);
        if x < 0.0 {
            s.push('-');
        }
        let _ = write!(s, "{}", ax as u64);
        return s;
    }
    // Shortest round-trip digits (Rust's flt2dec shortest mode: Grisu with exact Dragon fallback, closest of the
    // shortest candidates), as "d.ddde<E>".
    let sci = format!("{:e}", ax);
    let (mant, exp) = sci.split_once('e').expect("exponent");
    let e: i32 = exp.parse().expect("exp");
    let mut digits = String::with_capacity(17);
    for c in mant.chars() {
        if c != '.' {
            digits.push(c);
        }
    }
    let mut k = digits.len() as i32;
    let mut n = e + 1; // value = 0.digits * 10^n
                       // Halfway case: x exactly midway between two shortest candidates. Rust keeps one of them, V8's bignum-dtoa rounds
                       // the last digit to even (GenerateShortestDigits).
    if (digits.as_bytes()[k as usize - 1] - b'0') % 2 == 1 {
        if let Some((other, dn)) = tie_partner(ax, &digits, k - n) {
            digits = other;
            k = digits.len() as i32;
            n += dn;
        }
    }
    let mut s = String::with_capacity(k as usize + 8);
    if x < 0.0 {
        s.push('-');
    }
    if k <= n && n <= 21 {
        s.push_str(&digits);
        for _ in 0..(n - k) {
            s.push('0');
        }
    } else if 0 < n && n <= 21 {
        s.push_str(&digits[..n as usize]);
        s.push('.');
        s.push_str(&digits[n as usize..]);
    } else if -6 < n && n <= 0 {
        s.push_str("0.");
        for _ in 0..(-n) {
            s.push('0');
        }
        s.push_str(&digits);
    } else {
        let ee = n - 1;
        s.push_str(&digits[..1]);
        if k > 1 {
            s.push('.');
            s.push_str(&digits[1..]);
        }
        s.push('e');
        s.push(if ee >= 0 { '+' } else { '-' });
        let _ = write!(s, "{}", ee.abs());
    }
    s
}

/// If `ax` (finite, > 0) lies exactly halfway between the k-digit decimal `digits`·10^-s and a neighbour that also
/// round-trips, return the neighbour's digits (trailing zeros stripped) and the change of the decimal exponent n.
fn tie_partner(ax: f64, digits: &str, s: i32) -> Option<(String, i32)> {
    let b = ax.to_bits();
    let be = ((b >> 52) & 0x7ff) as i32;
    let (mut m, e) = if be == 0 {
        (b & 0x000f_ffff_ffff_ffff, -1074)
    } else {
        ((b & 0x000f_ffff_ffff_ffff) | (1u64 << 52), be - 1075)
    };
    // 2·x·10^s must be an odd integer O.
    let t = e + 1 + s;
    let o: u128 = if s >= 0 {
        if t > 0 || (m.trailing_zeros() as i32) != -t || s > 27 {
            return None;
        }
        ((m >> m.trailing_zeros()) as u128).checked_mul(5u128.checked_pow(s as u32)?)?
    } else {
        let p5 = 5u64.checked_pow((-s) as u32)?;
        if m % p5 != 0 {
            return None;
        }
        m /= p5;
        if t > 0 || (m.trailing_zeros() as i32) != -t {
            return None;
        }
        (m >> m.trailing_zeros()) as u128
    };
    let d: u128 = digits.parse().ok()?;
    let other = if o == 2 * d + 1 {
        d + 1
    } else if o + 1 == 2 * d {
        d - 1
    } else {
        return None;
    };
    let mut os = other.to_string();
    let dn = os.len() as i32 - digits.len() as i32; // carry 99..9 -> 100..0
                                                    // value = other · 10^-s ; with n' = n + dn and digits os
    let check = format!("{}e{}", os, -s);
    if check.parse::<f64>().ok()? != ax {
        return None;
    }
    while os.len() > 1 && os.ends_with('0') {
        os.pop();
    }
    if os == "0" {
        return None;
    }
    if dn < 0 {
        return None; // leading digit lost (e.g. 10 -> 9): not a candidate of the same length
    }
    Some((os, dn))
}

/// `x` > 0 as (d1 d2 ... dp, e) with x ~ d1.d2...dp * 10^e, rounded half up from the exact value.
fn precision_digits(x: f64, p: usize) -> (Vec<u8>, i32) {
    let split = |s: String| {
        let (m, e) = s.split_once('e').expect("exponent");
        let digits: Vec<u8> = m.bytes().filter(|c| *c != b'.').collect();
        (digits, e.parse::<i32>().expect("exponent"))
    };
    // Rust rounds exact ties to even. A tie shows up as a 5 in the next digit.
    if split(format!("{x:.p$e}")).0[p] == b'5' {
        let (mut digits, mut e) = split(format!("{x:.800e}")); // a double has at most 767 significant digits
        if digits[p] == b'5' && digits[p + 1..].iter().all(|&c| c == b'0') {
            digits.truncate(p);
            match digits.iter().rposition(|&c| c != b'9') {
                Some(i) => {
                    digits[i] += 1;
                    digits[i + 1..].fill(b'0');
                }
                None => {
                    digits.fill(b'0');
                    digits[0] = b'1';
                    e += 1;
                }
            }
            return (digits, e);
        }
    }
    split(format!("{x:.*e}", p - 1))
}

fn exponential(negative: bool, digits: &[u8], e: i32) -> String {
    let mut s = String::with_capacity(digits.len() + 8);
    if negative {
        s.push('-');
    }
    s.push(digits[0] as char);
    if digits.len() > 1 {
        s.push('.');
        s.extend(digits[1..].iter().map(|&c| c as char));
    }
    let _ = write!(s, "e{e:+}");
    s
}

/// `x.toExponential(d)`; `None` is `x.toExponential()`, which gives as many digits as needed.
///
/// # Panics
/// If `x` is finite and `d` is above 100, where JavaScript throws a RangeError.
pub fn to_exponential(x: f64, d: Option<u32>) -> String {
    if !x.is_finite() {
        return to_js_string(x);
    }
    assert!(
        d.unwrap_or(0) <= 100,
        "toExponential() argument must be between 0 and 100"
    );
    if x == 0.0 {
        return exponential(false, &vec![b'0'; d.unwrap_or(0) as usize + 1], 0);
    }
    let a = x.abs();
    let (digits, e) = match d {
        Some(d) => precision_digits(a, d as usize + 1),
        None => {
            // The digits of String(x), without the zeros that only place the decimal point.
            let s = to_js_string(a);
            let (m, e) = s.split_once('e').unwrap_or((&s, "0"));
            let point = m.find('.').unwrap_or(m.len()) as i32;
            let digits: Vec<u8> = m.bytes().filter(|c| *c != b'.').collect();
            let first = digits.iter().position(|&c| c != b'0').unwrap_or(0);
            let last = digits.iter().rposition(|&c| c != b'0').unwrap_or(0);
            let e = e.parse::<i32>().expect("exponent") + point - 1 - first as i32;
            (digits[first..=last].to_vec(), e)
        }
    };
    exponential(x < 0.0, &digits, e)
}

/// `x.toPrecision(p)`. (`x.toPrecision()` is `String(x)`.)
///
/// # Panics
/// If `x` is finite and `p` is not between 1 and 100, where JavaScript throws a RangeError.
pub fn to_precision(x: f64, p: u32) -> String {
    if !x.is_finite() {
        return to_js_string(x);
    }
    assert!(
        (1..=100).contains(&p),
        "toPrecision() argument must be between 1 and 100"
    );
    let p = p as usize;
    let (digits, e) = if x == 0.0 {
        (vec![b'0'; p], 0)
    } else {
        precision_digits(x.abs(), p)
    };
    if e < -6 || e >= p as i32 {
        return exponential(x < 0.0, &digits, e);
    }
    let mut s = String::with_capacity(p + 9);
    if x < 0.0 {
        s.push('-');
    }
    if e < 0 {
        s.push_str("0.");
        s.extend(std::iter::repeat_n('0', -e as usize - 1));
    }
    for (i, &c) in digits.iter().enumerate() {
        s.push(c as char);
        if i as i32 == e && i + 1 < p {
            s.push('.');
        }
    }
    s
}

/// `x.toString(radix)`.
///
/// # Panics
/// If `radix` is not between 2 and 36, where JavaScript throws a RangeError.
pub fn to_string_radix(x: f64, radix: u32) -> String {
    assert!((2..=36).contains(&radix), "toString() radix must be between 2 and 36");
    if radix == 10 || x == 0.0 || !x.is_finite() {
        return to_js_string(x);
    }
    // DoubleToRadixStringView, src/numbers/conversions.cc
    const DIGITS: &[u8; 36] = b"0123456789abcdefghijklmnopqrstuvwxyz";
    let r = radix as f64;
    let a = x.abs();
    let mut integer = crate::basic::floor(a);
    let mut fraction = a - integer;
    // Only as many fraction digits as the double's precision.
    let mut delta = (0.5 * (f64::from_bits(a.to_bits() + 1) - a)).max(f64::from_bits(1));
    let mut fraction_digits: Vec<u8> = Vec::new();
    if fraction >= delta {
        loop {
            fraction *= r;
            delta *= r;
            let digit = fraction as u8;
            fraction_digits.push(digit);
            fraction -= digit as f64;
            if (fraction > 0.5 || (fraction == 0.5 && digit & 1 == 1)) && fraction + delta > 1.0 {
                // Round up, carrying over trailing (radix - 1) digits.
                loop {
                    match fraction_digits.pop() {
                        None => {
                            integer += 1.0;
                            break;
                        }
                        Some(d) if (d as u32) + 1 < radix => {
                            fraction_digits.push(d + 1);
                            break;
                        }
                        Some(_) => {}
                    }
                }
                break;
            }
            if fraction < delta {
                break;
            }
        }
    }
    let mut out: Vec<u8> = Vec::new(); // the integer part, last digit first
    while integer / r >= 9007199254740992.0 {
        integer /= r; // digits beyond the precision are written as 0
        out.push(b'0');
    }
    loop {
        let remainder = crate::basic::rem(integer, r, 31);
        out.push(DIGITS[remainder as usize]);
        integer = (integer - remainder) / r;
        if integer <= 0.0 {
            break;
        }
    }
    if x < 0.0 {
        out.push(b'-');
    }
    out.reverse();
    if !fraction_digits.is_empty() {
        out.push(b'.');
        out.extend(fraction_digits.iter().map(|&d| DIGITS[d as usize]));
    }
    out.into_iter().map(char::from).collect()
}

/// `x.toFixed(d)`.
///
/// # Panics
/// If `d` is above 100, where JavaScript throws a RangeError.
pub fn to_fixed(x: f64, d: u32) -> String {
    assert!(d <= 100, "toFixed() argument must be between 0 and 100");
    if x.is_nan() {
        return "NaN".to_string();
    }
    if !(x.abs() < 1e21) {
        return to_js_string(x);
    }
    let neg = x < 0.0; // -0 is not < 0: prints without sign
    let b = x.abs().to_bits();
    let be = ((b >> 52) & 0x7ff) as i32;
    let (m, e) = if be == 0 {
        (b & 0x000f_ffff_ffff_ffff, -1074)
    } else {
        ((b & 0x000f_ffff_ffff_ffff) | (1u64 << 52), be - 1075)
    };
    // N = round_half_up(m * 2^e * 10^d)
    let digits: String = if m == 0 {
        "0".to_string()
    } else if let Some(n) = fixed_fast(m, e, d) {
        n.to_string()
    } else {
        fixed_big(m, e, d)
    };
    let mut s = String::with_capacity(digits.len() + d as usize + 3);
    if neg {
        s.push('-');
    }
    if d == 0 {
        s.push_str(&digits);
    } else {
        let dl = d as usize;
        if digits.len() <= dl {
            s.push_str("0.");
            for _ in 0..(dl - digits.len()) {
                s.push('0');
            }
            s.push_str(&digits);
        } else {
            let ip = digits.len() - dl;
            s.push_str(&digits[..ip]);
            s.push('.');
            s.push_str(&digits[ip..]);
        }
    }
    s
}

/// u128 fast path; None if the intermediate would not fit.
#[inline]
fn fixed_fast(m: u64, e: i32, d: u32) -> Option<u128> {
    if d > 38 {
        return None;
    }
    let p = 10u128.pow(d);
    // m < 2^53
    if e >= 0 {
        // integer m * 2^e (< 1e21 < 2^70) times 10^d
        let v = (m as u128) << e; // e <= 17 here since x < 1e21
        return v.checked_mul(p);
    }
    let v = (m as u128).checked_mul(p)?;
    let sh = (-e) as u32;
    if sh >= 128 {
        // v < 2^128 but may not be < 2^(sh-1); v < 2^127 guarantees rounding to 0
        if v < (1u128 << 127) {
            return Some(0);
        }
        return None;
    }
    let q = v >> sh;
    let r = v & ((1u128 << sh) - 1);
    let half = 1u128 << (sh - 1);
    Some(if r >= half { q + 1 } else { q })
}

/// Exact bignum path: little-endian u32 limbs.
fn fixed_big(m: u64, e: i32, d: u32) -> String {
    let mut a: Vec<u32> = vec![m as u32, (m >> 32) as u32];
    for _ in 0..d {
        mul_small(&mut a, 10);
    }
    if e >= 0 {
        shl(&mut a, e as u32);
    } else {
        let sh = (-e) as u32;
        // round half up: add 2^(sh-1), then shift right
        add_pow2(&mut a, sh - 1);
        shr(&mut a, sh);
    }
    to_dec(a)
}

fn trim(a: &mut Vec<u32>) {
    while a.len() > 1 && *a.last().unwrap() == 0 {
        a.pop();
    }
}

fn mul_small(a: &mut Vec<u32>, k: u32) {
    let mut c: u64 = 0;
    for l in a.iter_mut() {
        let t = (*l as u64) * (k as u64) + c;
        *l = t as u32;
        c = t >> 32;
    }
    if c != 0 {
        a.push(c as u32);
    }
}

fn shl(a: &mut Vec<u32>, s: u32) {
    let w = (s / 32) as usize;
    let b = s % 32;
    if b != 0 {
        let mut c = 0u32;
        for l in a.iter_mut() {
            let n = (*l << b) | c;
            c = *l >> (32 - b);
            *l = n;
        }
        if c != 0 {
            a.push(c);
        }
    }
    if w > 0 {
        a.splice(0..0, std::iter::repeat_n(0, w));
    }
}

fn shr(a: &mut Vec<u32>, s: u32) {
    let w = (s / 32) as usize;
    let b = s % 32;
    if w >= a.len() {
        a.clear();
        a.push(0);
        return;
    }
    a.drain(0..w);
    if b != 0 {
        let n = a.len();
        for i in 0..n {
            let hi = if i + 1 < n { a[i + 1] << (32 - b) } else { 0 };
            a[i] = (a[i] >> b) | hi;
        }
    }
    trim(a);
}

fn add_pow2(a: &mut Vec<u32>, p: u32) {
    let w = (p / 32) as usize;
    while a.len() <= w {
        a.push(0);
    }
    let mut c: u64 = 1u64 << (p % 32);
    let mut i = w;
    while c != 0 {
        if i == a.len() {
            a.push(0);
        }
        let t = a[i] as u64 + c;
        a[i] = t as u32;
        c = t >> 32;
        i += 1;
    }
}

fn to_dec(mut a: Vec<u32>) -> String {
    trim(&mut a);
    let mut chunks: Vec<u32> = Vec::new();
    while !(a.len() == 1 && a[0] == 0) {
        let mut r: u64 = 0;
        for l in a.iter_mut().rev() {
            let t = (r << 32) | (*l as u64);
            *l = (t / 1_000_000_000) as u32;
            r = t % 1_000_000_000;
        }
        chunks.push(r as u32);
        trim(&mut a);
    }
    if chunks.is_empty() {
        return "0".to_string();
    }
    let mut s = String::new();
    let _ = write!(s, "{}", chunks.last().unwrap());
    for c in chunks.iter().rev().skip(1) {
        let _ = write!(s, "{:09}", c);
    }
    s
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn basics() {
        assert_eq!(to_js_string(1e21), "1e+21");
        assert_eq!(to_js_string(1e-7), "1e-7");
        assert_eq!(to_js_string(1.5e-7), "1.5e-7");
        assert_eq!(to_js_string(0.000001), "0.000001");
        assert_eq!(to_js_string(123456789012345680000.0), "123456789012345680000");
        assert_eq!(to_fixed(0.5, 0), "1");
        assert_eq!(to_fixed(2.5, 0), "3");
        assert_eq!(to_fixed(-2.5, 0), "-3");
        assert_eq!(to_fixed(1.005, 2), "1.00");
        assert_eq!(to_fixed(-1e-300, 0), "-0");
        assert_eq!(to_fixed(-0.0, 2), "0.00");
        assert_eq!(to_fixed(1e20, 2), "100000000000000000000.00");
        assert_eq!(to_fixed(5e-324, 100).len(), 102);
    }
}
