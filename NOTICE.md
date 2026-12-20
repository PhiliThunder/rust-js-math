# Sources and licenses

The crate is MIT-licensed (`LICENSE`). These parts are ported from other projects and keep their licenses:

| Files | Ported from | License |
|---|---|---|
| `src/fdlibm.rs`; `acosh`, `asinh`, `atanh` in `src/lib.rs`; `sinh`, `cosh` of V8 15.8 in `src/crlibm/mod.rs` | V8, `src/base/ieee754.cc`, adapted from Sun's fdlibm | `LICENSES/fdlibm.txt`, `LICENSES/V8.txt` |
| `src/basic.rs` (`hypot`, `round`, special cases of `pow`) | V8, `src/builtins/math.tq`, `src/numbers/ieee754.cc` | `LICENSES/V8.txt` |
| `src/basic.rs` (`fmod_finite`) | musl, `src/math/fmod.c` | `LICENSES/musl.txt` (MIT) |
| `src/dtoa.rs` (`to_string_radix`, layout of the other formats), `src/parse.rs` | V8, `src/numbers/conversions.cc` | `LICENSES/V8.txt` |
| `src/typed.rs` (sort) | V8, `src/builtins/typed-array-sort.tq`, `src/runtime/runtime-typedarray.cc` | `LICENSES/V8.txt` |
| `src/stdsort.rs` (`msvc`) | Microsoft STL, `stl/inc/algorithm` | `LICENSES/Microsoft-STL.txt` (Apache-2.0 WITH LLVM-exception) |
| `src/stdsort.rs` (`libcxx`) | LLVM libc++, `libcxx/include/__algorithm/sort.h` and the heap functions next to it | `LICENSES/LLVM.txt` (Apache-2.0 WITH LLVM-exception) |
| `src/sort.rs` | V8, `third_party/v8/builtins/array-sort.tq`, derived from CPython's `listobject.c` | `LICENSES/Python.txt` |
| `src/crlibm/llvm_atan.rs`, `src/crlibm/llvm_atan_table.rs` | LLVM libc, `atan` and `atan2` | `LICENSES/LLVM.txt` (Apache-2.0 WITH LLVM-exception) |
| `src/armpow.rs`, `src/armpow_tables.rs` | Arm Optimized Routines v24.05, `math/pow.c`, `pow_log_data.c`, `exp_data.c` | `LICENSES/Arm-Optimized-Routines.txt` (MIT OR Apache-2.0 WITH LLVM-exception) |
| `src/amdtanh.rs` | AMD win-libm, `tanh.c`, `libm_inlines.h` | `LICENSES/AMD-win-libm.txt` (MIT) |

Versions: V8 13.6.233.17 and the branches `branch-heads/15.8` and `branch-heads/15.9`, Microsoft STL at commit
`e1ed302683e5`, libc++ at commit `6efd62d3b09c`.

The rest of `src/crlibm` is this crate's own code: correct rounding fixes the result, so it needs no port.

`pow` and the V8 15.8 `tanh` reach V8 through the Windows C runtime, which is built from the Arm and AMD code above.
The code and tables here come from the published sources. The compiled hosts were only inspected to see which
operations the compiler had fused, and which build options were used.
