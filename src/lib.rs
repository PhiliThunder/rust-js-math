//! JavaScript's `Math` for Rust, bit-exact to V8 (Node.js 24, Edge 158 and 159), plus `%`, `x | 0`, `String(x)`, `toFixed`,
//! `toPrecision`, `parseFloat`, `parseInt` and the order of `Array.prototype.sort`.
//!
//! Use it when you port JavaScript to Rust and the results differ in the last digit: `f64::powf`, `f64::exp` and
//! friends call the platform's math library, which is not the one behind `Math.pow` and `Math.exp`. The functions here
//! return the same 64 bits as the JavaScript engine. Compare them with [`f64::to_bits`]: `==` treats -0 and 0 as equal,
//! and a NaN as unequal to itself.
//!
//! V8 changed its `Math` implementation between versions, so there is one module per recorded behaviour and you
//! pick one explicitly:
//!
//! | module | recorded from | transcendental functions | sort |
//! |---|---|---|---|
//! | [`v8_13_6`] | Node 24 (V8 13.6), Windows x64 | V8's fdlibm port | TimSort |
//! | [`v8_15_8`] | Edge 158 (V8 15.8), Windows x64 | LLVM libc, except `sinh`, `cosh`, `tanh` | PowerSort |
//! | [`v8_15_9`] | Edge 159 (V8 15.9), Windows x64 | LLVM libc | PowerSort |
//!
//! ```
//! use js_math::v8_13_6 as js;
//!
//! assert_eq!(js::round(-2.5), -2.0); // Math.round(-2.5)
//! assert_eq!(js::to_int32(4294967297.0), 1); // 4294967297 | 0
//! assert_eq!(js::to_js_string(1e21), "1e+21"); // String(1e21)
//! assert_eq!(js::to_fixed(1.005, 2), "1.00"); // (1.005).toFixed(2)
//!
//! let mut v = vec![3.0, 1.0, 2.0];
//! js::sort_by(&mut v, |a, b| a - b); // v.sort((a, b) => a - b)
//! assert_eq!(v, [1.0, 2.0, 3.0]);
//! ```
//!
//! The README has the exact scope, the evidence and the known limits. In short: only V8 on 64-bit Windows with an
//! FMA3 CPU was recorded, and `pow` (all modules) and `tanh` (`v8_15_8`) come from the C runtime there, so V8 on
//! other systems can differ in those.

// The ported functions keep the shape of their sources, so that they can be compared side by side: `(x - x) / (x - x)`
// makes a NaN, and `!(x < y)` is also true for NaN.
#![allow(
    clippy::eq_op,
    clippy::neg_cmp_op_on_partial_ord,
    clippy::wrong_self_convention,
    clippy::needless_late_init,
    clippy::manual_range_contains,
    clippy::explicit_counter_loop,
    clippy::precedence,
    clippy::manual_is_multiple_of
)]

mod amdtanh;
mod armpow;
mod basic;
mod crlibm;
mod dtoa;
mod fdlibm;
mod parse;
mod softfma;
mod sort;
mod stdsort;
mod typed;

/// `Math.acosh`, `asinh` and `atanh`: the same fdlibm formulas in both V8 versions, over that version's `log` and
/// `log1p` (src/base/ieee754.cc).
macro_rules! inverse_hyperbolic {
    ($log:path, $log1p:path, $signaling_nan:literal) => {
        const LN2: f64 = std::f64::consts::LN_2;
        const SIGNALING_NAN: f64 = f64::from_bits($signaling_nan);

        /// `Math.acosh(x)`
        pub fn acosh(x: f64) -> f64 {
            let hx = (x.to_bits() >> 32) as i32;
            if hx < 0x3ff0_0000 {
                SIGNALING_NAN // x < 1
            } else if hx >= 0x41b0_0000 {
                if hx >= 0x7ff0_0000 {
                    x + x
                } else {
                    $log(x) + LN2
                }
            } else if x == 1.0 {
                0.0
            } else if hx > 0x4000_0000 {
                let t = x * x;
                $log(2.0 * x - 1.0 / (x + (t - 1.0).sqrt()))
            } else {
                let t = x - 1.0;
                $log1p(t + (2.0 * t + t * t).sqrt())
            }
        }

        /// `Math.asinh(x)`
        pub fn asinh(x: f64) -> f64 {
            let hx = (x.to_bits() >> 32) as i32;
            let ix = hx & 0x7fff_ffff;
            if ix >= 0x7ff0_0000 {
                return x + x;
            }
            if ix < 0x3e30_0000 {
                return x;
            }
            let w = if ix > 0x41b0_0000 {
                $log(x.abs()) + LN2
            } else if ix > 0x4000_0000 {
                let t = x.abs();
                $log(2.0 * t + 1.0 / ((x * x + 1.0).sqrt() + t))
            } else {
                let t = x * x;
                $log1p(x.abs() + t / (1.0 + (1.0 + t).sqrt()))
            };
            if hx > 0 {
                w
            } else {
                -w
            }
        }

        /// `Math.atanh(x)`
        pub fn atanh(x: f64) -> f64 {
            let a = x.abs();
            if a.is_nan() || a > 1.0 {
                return SIGNALING_NAN;
            }
            if a == 1.0 {
                return if x > 0.0 { f64::INFINITY } else { f64::NEG_INFINITY };
            }
            let ix = (a.to_bits() >> 32) as i32;
            if ix < 0x3e30_0000 {
                return x;
            }
            let t = if ix < 0x3fe0_0000 {
                let t = a + a;
                0.5 * $log1p(t + t * a / (1.0 - a))
            } else {
                0.5 * $log1p((a + a) / (1.0 - a))
            };
            if x.is_sign_positive() {
                t
            } else {
                -t
            }
        }
    };
}

/// V8 13.6 (Node 24) on 64-bit Windows.
pub mod v8_13_6 {
    pub use crate::basic::{abs, ceil, clz32, f16round, floor, fround, hypot, hypot2, hypot3, imul, max, min};
    pub use crate::basic::{pow, round, sign, sqrt, to_int32, to_uint32, trunc};
    pub use crate::dtoa::{to_exponential, to_fixed, to_js_string, to_precision, to_string_radix};
    pub use crate::fdlibm::{acos, asin, atan, atan2, cbrt, cos, cosh, exp, expm1};
    pub use crate::fdlibm::{log, log10, log1p, log2, sin, sinh, tan, tanh};
    pub use crate::parse::{parse_float, parse_int, parse_number};
    pub use crate::typed::typed_sort_by;
    inverse_hyperbolic!(crate::fdlibm::log, crate::fdlibm::log1p, 0x7ff0_0000_0000_0001);

    /// `a % b`
    #[inline]
    pub fn rem(a: f64, b: f64) -> f64 {
        crate::basic::rem(a, b, 31) // Smis are int32 without pointer compression
    }

    /// `typedArray.sort()`: ascending numbers, -0 before 0, and `NaN` last. NaNs with different bits come out in V8's order.
    pub fn typed_sort<T: Copy + Into<f64>>(v: &mut [T]) {
        crate::typed::sort(v, crate::stdsort::msvc::sort)
    }

    /// `v.sort(cmp)`: the same order, and the same comparator calls, as V8 13.6 (TimSort).
    ///
    /// The comparator returns a number as in JavaScript; `NaN` counts as 0.
    #[inline]
    pub fn sort_by<T, F: FnMut(&T, &T) -> f64>(v: &mut [T], cmp: F) {
        crate::sort::sort_v8_13(v, cmp)
    }
}

/// V8 15.8 (Edge 158) on 64-bit Windows.
pub mod v8_15_8 {
    pub use crate::basic::{abs, ceil, clz32, f16round, floor, fround, hypot, hypot2, hypot3, imul, max, min};
    pub use crate::basic::{pow, round, sign, sqrt, to_int32, to_uint32, trunc};
    pub use crate::crlibm::v15_8::{cosh, sinh, tanh};
    pub use crate::crlibm::{acos, asin, atan, atan2, cbrt, cos, exp, expm1};
    pub use crate::crlibm::{log, log10, log1p, log2, sin, tan};
    pub use crate::dtoa::{to_exponential, to_fixed, to_js_string, to_precision, to_string_radix};
    pub use crate::parse::{parse_float, parse_int, parse_number};
    pub use crate::typed::{sum_precise, typed_sort_by};
    inverse_hyperbolic!(crate::crlibm::log, crate::crlibm::log1p, 0x7ff4_0000_0000_0000);

    /// `a % b`
    #[inline]
    pub fn rem(a: f64, b: f64) -> f64 {
        crate::basic::rem(a, b, 30) // Smis are int31 with pointer compression
    }

    /// `typedArray.sort()`: ascending numbers, -0 before 0, and `NaN` last. NaNs with different bits come out in V8's order.
    pub fn typed_sort<T: Copy + Into<f64>>(v: &mut [T]) {
        crate::typed::sort(v, crate::stdsort::libcxx::sort)
    }

    /// `v.sort(cmp)`: the same order, and the same comparator calls, as V8 15.8 (PowerSort).
    ///
    /// The comparator returns a number as in JavaScript; `NaN` counts as 0.
    #[inline]
    pub fn sort_by<T, F: FnMut(&T, &T) -> f64>(v: &mut [T], cmp: F) {
        crate::sort::sort_v8_15(v, cmp)
    }
}

/// V8 15.9 (Edge 159) on 64-bit Windows.
pub mod v8_15_9 {
    pub use crate::basic::{abs, ceil, clz32, f16round, floor, fround, hypot, hypot2, hypot3, imul, max, min};
    pub use crate::basic::{pow, round, sign, sqrt, to_int32, to_uint32, trunc};
    pub use crate::crlibm::v15_9::{cosh, sinh, tanh};
    pub use crate::crlibm::{acos, asin, atan, atan2, cbrt, cos, exp, expm1};
    pub use crate::crlibm::{log, log10, log1p, log2, sin, tan};
    pub use crate::dtoa::{to_exponential, to_fixed, to_js_string, to_precision, to_string_radix};
    pub use crate::parse::{parse_float, parse_int, parse_number};
    pub use crate::typed::{sum_precise, typed_sort_by};
    inverse_hyperbolic!(crate::crlibm::log, crate::crlibm::log1p, 0x7ff4_0000_0000_0000);

    /// `a % b`
    #[inline]
    pub fn rem(a: f64, b: f64) -> f64 {
        crate::basic::rem(a, b, 30) // Smis are int31 with pointer compression
    }

    /// `typedArray.sort()`: ascending numbers, -0 before 0, and `NaN` last. NaNs with different bits come out in V8's order.
    pub fn typed_sort<T: Copy + Into<f64>>(v: &mut [T]) {
        crate::typed::sort(v, crate::stdsort::libcxx::sort)
    }

    /// `v.sort(cmp)`: the same order, and the same comparator calls, as V8 15.9 (PowerSort).
    ///
    /// The comparator returns a number as in JavaScript; `NaN` counts as 0.
    #[inline]
    pub fn sort_by<T, F: FnMut(&T, &T) -> f64>(v: &mut [T], cmp: F) {
        crate::sort::sort_v8_15(v, cmp)
    }
}

/// Runs the examples in the README as tests.
#[cfg(doctest)]
#[doc = include_str!("../README.md")]
pub struct Readme;

#[doc(hidden)]
pub mod __dev {
    pub use crate::amdtanh::tanh_soft;
    pub use crate::armpow::pow_soft;
}
