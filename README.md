# js-math for Rust

JavaScript's `Math` for Rust, bit-exact to V8, the engine in Node.js, Chrome and Edge. It also covers `%`, `x | 0`,
`String(x)`, `toFixed`, `toPrecision`, `parseFloat`, `parseInt` and the order of `Array.prototype.sort`.

It reproduces three V8 builds on 64-bit Windows: Node 24, Edge 158 and Edge 159. There are no dependencies and no C code.

**A note from the maintainer:** I needed this while porting a JavaScript project to Rust, and figured it might save someone else some time, or an AI agent some tokens.

## When you need it

You port JavaScript or TypeScript to Rust and some results differ in the last digit. `x.powf(y)` is not always
`Math.pow(x, y)`, and `x.exp()`, `x.ln()` and `x.sin()` are not always `Math.exp`, `Math.log` and `Math.sin`, because
each side uses a different math library. Such differences grow through a simulation, break snapshot tests and hide real
porting bugs.

The JavaScript engine matters too. Of the 4,051 inputs to `Math.exp` recorded here, Node 24 and Edge 159 give different
results for 426:

```rust
use js_math::{v8_13_6 as node, v8_15_9 as edge};

let x = 55.284925842196;
assert_eq!(node::exp(x).to_bits(), 0x44eb_151d_e61c_a82e);
assert_eq!(edge::exp(x).to_bits(), 0x44eb_151d_e61c_a82f);
```

Compare results with `to_bits()`. With `==`, `-0.0` equals `0.0`, and a NaN does not even equal itself.

## Getting started

Run this in your Rust project (Rust 1.83 or later):

```sh
cargo add --git https://github.com/PhiliThunder/rust-js-math
```

It adds the crate `js-math` to the project. Only the repository has `rust-` in front of its name. In code, the crate is
`js_math`:

```rust
use js_math::v8_15_9 as js;

assert_eq!(js::round(-2.5), -2.0); // Math.round(-2.5)
assert_eq!(js::to_fixed(1.005, 2), "1.00"); // (1.005).toFixed(2)
assert_eq!(js::parse_int("12px", 0), 12.0); // parseInt("12px")
```

`cargo doc --open -p js-math` shows the documentation of every function.

| JavaScript | Rust standard library | This crate |
|---|---|---|
| `Math.pow(x, y)`, `x ** y` | `x.powf(y)`: can differ in the last digit | `js::pow(x, y)` |
| `Math.exp(x)`, `Math.log(x)`, `Math.sin(x)`, ... | `x.exp()`, `x.ln()`, `x.sin()`: can differ in the last digit | `js::exp(x)`, `js::log(x)`, `js::sin(x)` |
| `Math.hypot(x, y)` | `x.hypot(y)`: can differ in the last digit | `js::hypot(&[x, y])` |
| `Math.round(-2.5)` is `-2` | `(-2.5f64).round()` is `-3` | `js::round(-2.5)` is `-2` |
| <code>4294967297 &#124; 0</code> is `1` | `4294967297.0_f64 as i32` is `2147483647` | `js::to_int32(4294967297.0)` is `1` |
| `String(1e21)` is `"1e+21"` | `1e21_f64.to_string()` is `"1000000000000000000000"` | `js::to_js_string(1e21)` |
| `(2.5).toFixed(0)` is `"3"` | `format!("{:.0}", 2.5)` is `"2"` | `js::to_fixed(2.5, 0)` |
| `parseInt("12px")` is `12` | `"12px".parse::<i32>()` is an error | `js::parse_int("12px", 0)` is `12` |
| `v.sort((a, b) => a - b)` | `sort_by` needs an `Ordering` and a consistent comparator | `js::sort_by(&mut v, \|a, b\| a - b)` |

## Pick an engine

There is one module per recorded V8 build. Choose the one your JavaScript results come from.

| Module | Recorded from | `exp`, `log`, `sin`, ... | `sinh`, `cosh`, `tanh` | `sort` |
|---|---|---|---|---|
| `v8_13_6` | Node 24.14.1 | V8's fdlibm port | fdlibm | TimSort |
| `v8_15_8` | Edge 158 | LLVM libc | fdlibm formulas; AMD's `tanh` | PowerSort |
| `v8_15_9` | Edge 159 | LLVM libc | LLVM libc | PowerSort |

Not sure? Record your engine and compare it with all three, in a checkout of this repository:

```sh
node tools/record.js out.jsonl
cargo run --release --example check -- out.jsonl
```

For a browser, open `tools/record.html`, save the file and pass its path to the same `check` command. The result is a
table with one row per function: `-` means that every recorded result matches, a number counts the differences.

If no module matches, please open an issue with the engine's version and the mismatches that `check` prints.

## What is covered

- `Math`: `abs acos acosh asin asinh atan atan2 atanh cbrt ceil clz32 cos cosh exp expm1 f16round floor fround hypot
  imul log log10 log1p log2 max min pow round sign sin sinh sqrt sumPrecise tan tanh trunc`. That is all of them except
  `Math.random`, whose seed JavaScript does not show. (`sumPrecise` is not in `v8_13_6`, because Node 24 does not have it.)
- Operators: `**` (`pow`), `%` (`rem`), `x | 0` (`to_int32`), `x >>> 0` (`to_uint32`)
- Number to text: `String(x)` (`to_js_string`), `toString(radix)` (`to_string_radix`), `toFixed`, `toPrecision`,
  `toExponential`
- Text to number: `Number(s)` (`parse_number`), `parseFloat`, `parseInt`
- `array.sort(compare)` (`sort_by`) and `typedArray.sort(compare)` (`typed_sort_by`): the same order and the same
  comparator calls, also when the comparator is inconsistent or returns `NaN`
- `typedArray.sort()` (`typed_sort`): the same order, also of NaNs with different bits

The functions take Rust numbers, strings and slices. They do not convert other JavaScript values or handle arrays with
holes, and `max` and `min` take two arguments. Where JavaScript throws a `RangeError`, such as `toFixed(101)`, the crate
panics.

## Limits

- **`pow` depends on the operating system.** V8 calls the C runtime for it. All modules give the Windows result, on a
  CPU with FMA3. The same holds for `tanh` in `v8_15_8`.
- **Other engines may differ.** V8 on Linux, macOS and ARM was not recorded, nor was Chrome itself, and V8 changes
  between versions: Edge 158 and 159 already differ.
- **NaN bits** from calculations are reproduced on x86-64 only. JavaScript code can see them only through typed arrays.

These limits are about the engine being copied. The crate itself gives the same numbers on every target, apart from NaN bits.

## How it was checked

`cargo test --release` in this repository compares 545,258 recorded results with the crate, bit for bit:

| Recording | Results |
|---|---|
| Node 24.14.1 | 188,812, and 816 more sort cases |
| Edge 158 | 126,253, and 39,040 more random, hard and sort cases |
| Edge 159 | 190,337 |

Edge 158 was recorded first, with fewer functions. These parts of `v8_15_8` were not recorded. They rest on V8's source,
which is the same in 15.8 and 15.9 for them, and on the Edge 159 results:

- `acosh`, `asinh`, `atanh`, `sign`, `abs`, `clz32`, `f16round`, `max`, `min`, `sum_precise`
- `to_exponential`, `to_precision`, `to_string_radix`, `parse_number`, `parse_float`, `parse_int`
- `typed_sort`, `typed_sort_by`

Larger comparisons outside the test suite, with no difference left:

- 18 functions on 150,000 further inputs each, against Node 24, Edge 158 and Edge 159
- 27 functions on 40,000 inputs each, spread evenly over all exponents, against Node 24 and Edge 159
- a recording about seven times as long as the ones above, against Node 24 and Edge 159

The correctly rounded functions evaluate in double-double arithmetic and fall back to 512-bit arithmetic when the
rounding is in doubt. The unit tests compare the two; `JS_MATH_XN=1000000` sets the number of inputs per function.

All of this is testing, not a proof.

## Speed

Nanoseconds per call on a Zen 3 desktop CPU (`cargo run --release --example bench`):

| | `exp` | `log` | `sin` | `acos` | `atan2` | `tanh` | `pow` |
|---|---|---|---|---|---|---|---|
| `v8_13_6` | 9 | 7 | 18 | 10 | 12 | 17 | 11 |
| `v8_15_9` | 12 | 26 | 32 | 56 | 24 | 34 | 11 |

## AI use in this project

For transparency: the code, tests and documentation of this crate were written by an LLM, Claude (Anthropic), directed by
the maintainer. The algorithms are not the model's inventions: most are ported from V8, LLVM libc, Arm Optimized Routines
and the other projects listed in [NOTICE.md](NOTICE.md).

The code has not been reviewed line by line by a person. Judge it by the recordings instead: the expected results come from
real Node.js and Edge runs, not from the model, and you can repeat both the recording and the comparison yourself.

## Not on crates.io

This crate is only on GitHub, because nobody has reviewed the code by hand yet. Reviews are welcome: please open an issue.
The licenses allow anyone to publish it. If you do, please link to this repository and keep the note on AI use.

## Related crates

- [`ferrigura-jsmath`](https://crates.io/crates/ferrigura-jsmath) has 11 of the `Math` functions as in Chromium 151 and
  Node 24, checked on ARM macOS. It uses the platform's `pow`.
- [`ryu-js`](https://crates.io/crates/ryu-js) has `String(x)` and `toFixed`.

## License

MIT, with parts under the licenses of the projects they were ported from: V8, fdlibm, CPython, LLVM, Microsoft STL, Arm
Optimized Routines, AMD win-libm and musl. [NOTICE.md](NOTICE.md) lists them. js-math is not affiliated with any of these
projects.
