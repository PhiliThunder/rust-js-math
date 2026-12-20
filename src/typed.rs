//! `TypedArray.prototype.sort` (V8, src/builtins/typed-array-sort.tq and src/runtime/runtime-typedarray.cc) and
//! `Math.sumPrecise`.

use crate::stdsort::Less;
use std::cmp::Ordering;

/// `typedArray.sort()`: ascending numbers, -0 before 0, and `NaN` last. `std_sort` is the `std::sort` V8 was built with.
pub fn sort<T: Copy + Into<f64>>(v: &mut [T], std_sort: fn(&mut [T], Less<T>)) {
    if v.iter().filter(|&&x| x.into().is_nan()).nth(1).is_some() {
        // Only the order of several NaNs depends on the algorithm.
        return std_sort(v, |a, b| compare(a, b) == Ordering::Less);
    }
    v.sort_unstable_by(compare)
}

/// `CompareNum` in V8: all NaNs are equal.
fn compare<T: Copy + Into<f64>>(a: &T, b: &T) -> Ordering {
    let (a, b): (f64, f64) = ((*a).into(), (*b).into());
    match a.partial_cmp(&b) {
        Some(Ordering::Equal) if a == 0.0 => b.is_sign_negative().cmp(&a.is_sign_negative()),
        Some(order) => order,
        None => a.is_nan().cmp(&b.is_nan()),
    }
}

/// `typedArray.sort(cmp)`: the same order, and the same comparator calls, as V8's merge sort for typed arrays.
///
/// The comparator returns a number as in JavaScript; `NaN` counts as 0.
pub fn typed_sort_by<T: Copy, F: FnMut(&T, &T) -> f64>(v: &mut [T], mut cmp: F) {
    if v.len() > 1 {
        let mut work = v.to_vec();
        merge_sort(&mut work, v, &mut cmp);
    }
}

/// Both slices hold the same elements; the sorted ones end up in `target`.
fn merge_sort<T: Copy, F: FnMut(&T, &T) -> f64>(source: &mut [T], target: &mut [T], cmp: &mut F) {
    let middle = source.len() / 2;
    if middle > 1 {
        merge_sort(&mut target[..middle], &mut source[..middle], cmp);
    }
    if source.len() - middle > 1 {
        merge_sort(&mut target[middle..], &mut source[middle..], cmp);
    }
    let (mut left, mut right) = (0, middle);
    for t in target.iter_mut() {
        // !(c > 0) is V8's `c <= 0` with NaN counted as 0
        let take_left = left < middle && (right >= source.len() || !(cmp(&source[left], &source[right]) > 0.0));
        let from = if take_left { &mut left } else { &mut right };
        *t = source[*from];
        *from += 1;
    }
}

const LIMBS: usize = 68; // 32-bit digits from 2^-1074: 2098 bits for a double, the rest for carries

/// `Math.sumPrecise(values)`: the exact sum, rounded once. An empty sum is -0.
pub fn sum_precise(values: &[f64]) -> f64 {
    let mut limbs = [0i64; LIMBS];
    let (mut plus_inf, mut minus_inf, mut nan, mut minus_zero) = (false, false, false, true);
    for (i, &x) in values.iter().enumerate() {
        minus_zero &= x == 0.0 && x.is_sign_negative();
        if !x.is_finite() {
            nan |= x.is_nan();
            plus_inf |= x == f64::INFINITY;
            minus_inf |= x == f64::NEG_INFINITY;
            continue;
        }
        let bits = x.to_bits();
        let e = ((bits >> 52) & 0x7ff) as usize;
        let m = (bits & ((1 << 52) - 1)) | ((e != 0) as u64) << 52;
        let shift = e.max(1) - 1; // x = m * 2^(shift - 1074)
        let wide = (m as u128) << (shift % 32);
        for k in 0..3 {
            let part = (wide >> (32 * k)) as u32 as i64;
            limbs[shift / 32 + k] += if x < 0.0 { -part } else { part };
        }
        if i % (1 << 30) == (1 << 30) - 1 {
            carry(&mut limbs);
        }
    }
    if nan || (plus_inf && minus_inf) {
        return f64::NAN;
    }
    if plus_inf || minus_inf {
        return if plus_inf { f64::INFINITY } else { f64::NEG_INFINITY };
    }
    if minus_zero {
        return -0.0;
    }
    let negative = carry(&mut limbs) < 0;
    if negative {
        limbs.iter_mut().for_each(|l| *l = -*l);
        carry(&mut limbs);
    }
    let Some(top) = limbs.iter().rposition(|&l| l != 0) else {
        return 0.0;
    };
    // The highest 96 bits, with a sticky bit for the rest; `low` is the limb the window starts at.
    let low = top.saturating_sub(2);
    let window = (low..=top).rev().fold(0u128, |w, i| w << 32 | limbs[i] as u128);
    let sticky = limbs[..low].iter().any(|&l| l != 0);
    let length = 128 - window.leading_zeros() as usize;
    let position = low * 32 + length; // the sum is below 2^(position - 1074)
    let drop = length.saturating_sub(53);
    let mut m = (window >> drop) as u64;
    if drop > 0 {
        let rest = window & ((1 << drop) - 1);
        let half = 1u128 << (drop - 1);
        m += (rest > half || (rest == half && (sticky || m & 1 == 1))) as u64;
    }
    // Without dropped bits the sum is below 2^(53 - 1074 + 32 * low) and low is 0: a subnormal or the first normals.
    let exponent = if drop > 0 { position - 53 } else { 0 };
    let magnitude = if exponent > 2045 {
        f64::INFINITY
    } else {
        // m * 2^(exponent - 1074); the addition carries a rounded-up 2^53 into the exponent
        f64::from_bits(((exponent as u64) << 52) + m)
    };
    if negative {
        -magnitude
    } else {
        magnitude
    }
}

/// Bring every limb but the last into 0..2^32. Returns the last one, which has the sign of the sum.
fn carry(limbs: &mut [i64; LIMBS]) -> i64 {
    for i in 0..LIMBS - 1 {
        limbs[i + 1] += limbs[i] >> 32;
        limbs[i] &= 0xffff_ffff;
    }
    limbs[LIMBS - 1]
}
