//! String -> number as V8 does it (src/numbers/conversions.cc): `Number(s)`, `parseFloat(s)` and `parseInt(s, radix)`.
//! The decimal conversion itself is Rust's, which is correctly rounded like V8's.

/// JavaScript's WhiteSpace and LineTerminator.
fn is_space(c: char) -> bool {
    matches!(c, '\t'..='\r' | ' ' | '\u{a0}' | '\u{1680}' | '\u{2000}'..='\u{200a}' | '\u{2028}' | '\u{2029}')
        || matches!(c, '\u{202f}' | '\u{205f}' | '\u{3000}' | '\u{feff}')
}

fn digit(c: u8, radix: u32) -> Option<u32> {
    (c as char).to_digit(radix)
}

/// Length of the longest prefix that is a decimal number (sign, digits, point, exponent), or 0.
fn decimal_prefix(b: &[u8]) -> usize {
    let digits = |mut i: usize| {
        let start = i;
        while i < b.len() && b[i].is_ascii_digit() {
            i += 1;
        }
        (i, i - start)
    };
    let sign = |i: usize| i + matches!(b.get(i), Some(b'+' | b'-')) as usize;
    let (mut i, int) = digits(sign(0));
    let mut frac = 0;
    if b.get(i) == Some(&b'.') {
        let (j, n) = digits(i + 1);
        frac = n;
        if int + frac > 0 {
            i = j;
        }
    }
    if int + frac == 0 {
        return 0;
    }
    if matches!(b.get(i), Some(b'e' | b'E')) {
        let (j, n) = digits(sign(i + 1));
        if n > 0 {
            i = j;
        }
    }
    i
}

/// The decimal number or Infinity at the start of `s`, and what follows it.
fn decimal(s: &str) -> Option<(f64, &str)> {
    let n = decimal_prefix(s.as_bytes());
    if n > 0 {
        return Some((s[..n].parse().ok()?, &s[n..]));
    }
    let (value, rest) = match s.as_bytes().first()? {
        b'-' => (f64::NEG_INFINITY, &s[1..]),
        b'+' => (f64::INFINITY, &s[1..]),
        _ => (f64::INFINITY, s),
    };
    Some((value, rest.strip_prefix("Infinity")?))
}

/// The digits at the start of `b` in radix 2^bits, rounded to nearest, ties to even; and how many there are.
fn power_of_two(b: &[u8], bits: u32) -> (f64, usize) {
    let (mut m, mut dropped, mut sticky, mut n) = (0u64, 0u64, false, 0);
    while let Some(d) = b.get(n).and_then(|&c| digit(c, 1 << bits)) {
        if m >> (64 - bits) == 0 {
            m = (m << bits) | d as u64;
        } else {
            dropped += bits as u64;
            sticky |= d != 0;
        }
        n += 1;
    }
    // m has at least 60 significant bits when digits were dropped, so the sticky bit sits below the rounding bit.
    let value = (m | sticky as u64) as f64;
    let scale = if dropped > 1023 {
        f64::INFINITY
    } else {
        f64::from_bits((dropped + 1023) << 52)
    };
    (if m == 0 { 0.0 } else { value * scale }, n)
}

/// `Number(s)` for a string: the whole string must be a number, apart from white space around it.
pub fn parse_number(s: &str) -> f64 {
    let s = s.trim_matches(is_space);
    if s.is_empty() {
        return 0.0;
    }
    let b = s.as_bytes();
    if b[0] == b'0' && b.len() > 1 {
        let bits = match b[1] | 0x20 {
            b'x' => 4,
            b'o' => 3,
            b'b' => 1,
            _ => 0,
        };
        if bits > 0 {
            let (value, n) = power_of_two(&b[2..], bits);
            return if n > 0 && n == b.len() - 2 { value } else { f64::NAN };
        }
    }
    match decimal(s) {
        Some((value, "")) => value,
        _ => f64::NAN,
    }
}

/// `parseFloat(s)`: the number at the start of the string, or `NaN`.
pub fn parse_float(s: &str) -> f64 {
    decimal(s.trim_start_matches(is_space)).map_or(f64::NAN, |(value, _)| value)
}

/// `parseInt(s, radix)`: the integer at the start of the string, or `NaN`.
///
/// `radix` 0 is JavaScript's default, as in `parseInt(s)`: 16 after `0x`, else 10. Any other radix outside 2 to 36 gives
/// `NaN`. Long numbers in a radix other than 10 or a power of two carry the same rounding errors as in V8.
pub fn parse_int(s: &str, radix: i32) -> f64 {
    let mut b = s.trim_start_matches(is_space).as_bytes();
    let negative = b.first() == Some(&b'-');
    if matches!(b.first(), Some(b'+' | b'-')) {
        b = &b[1..];
    }
    let mut radix = radix;
    if matches!(radix, 0 | 16) && b.len() >= 2 && b[0] == b'0' && b[1] | 0x20 == b'x' {
        b = &b[2..];
        radix = 16;
    } else if radix == 0 {
        radix = 10;
    }
    if !(2..=36).contains(&radix) {
        return f64::NAN;
    }
    let radix = radix as u32;
    let n = b.iter().take_while(|&&c| digit(c, radix).is_some()).count();
    if n == 0 {
        return f64::NAN;
    }
    let value = if radix == 10 {
        // ASCII digits only
        std::str::from_utf8(&b[..n]).map_or(f64::NAN, |t| t.parse().unwrap_or(f64::NAN))
    } else if radix.is_power_of_two() {
        power_of_two(b, radix.trailing_zeros()).0
    } else {
        generic(&b[..n], radix)
    };
    if negative {
        -value
    } else {
        value
    }
}

/// NumberParseIntHelper::HandleGenericCase: 32-bit parts, accumulated in a double.
fn generic(b: &[u8], radix: u32) -> f64 {
    let mut result = 0.0;
    let mut i = b.iter().take_while(|&&c| c == b'0').count();
    while i < b.len() {
        let (mut part, mut multiplier) = (0u32, 1u32);
        while i < b.len() {
            let m = multiplier * radix;
            if m > u32::MAX / 36 {
                break;
            }
            part = part * radix + digit(b[i], radix).unwrap_or(0);
            multiplier = m;
            i += 1;
        }
        result = result * multiplier as f64 + part as f64;
    }
    result
}
