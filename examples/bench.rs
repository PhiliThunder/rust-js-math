//! Per-call timing of the hot functions: cargo run --release --example bench
use std::hint::black_box;
use std::time::Instant;

fn inputs(n: usize, lo: f64, hi: f64) -> Vec<f64> {
    let mut s = 0x9e37_79b9_7f4a_7c15u64;
    (0..n)
        .map(|_| {
            s ^= s << 13;
            s ^= s >> 7;
            s ^= s << 17;
            lo + (hi - lo) * ((s >> 11) as f64 / 9007199254740992.0)
        })
        .collect()
}

fn time1(name: &str, f: fn(f64) -> f64, xs: &[f64]) {
    let reps = 20;
    let t = Instant::now();
    let mut acc = 0.0;
    for _ in 0..reps {
        for &x in xs {
            acc += f(black_box(x));
        }
    }
    let ns = t.elapsed().as_nanos() as f64 / (reps * xs.len()) as f64;
    black_box(acc);
    println!("{name:16} {ns:7.1} ns/call");
}

fn time2(name: &str, f: fn(f64, f64) -> f64, xs: &[f64], ys: &[f64]) {
    let reps = 20;
    let t = Instant::now();
    let mut acc = 0.0;
    for _ in 0..reps {
        for (&x, &y) in xs.iter().zip(ys) {
            acc += f(black_box(x), black_box(y));
        }
    }
    let ns = t.elapsed().as_nanos() as f64 / (reps * xs.len()) as f64;
    black_box(acc);
    println!("{name:16} {ns:7.1} ns/call");
}

fn main() {
    let n = std::env::args().nth(1).and_then(|s| s.parse().ok()).unwrap_or(20000);
    let e = inputs(n, -20.0, 20.0);
    let l = inputs(n, 1e-3, 1e4);
    let a = inputs(n, -6.3, 6.3);
    let u = inputs(n, -1.0, 1.0);
    let p = inputs(n, 0.0, 100.0);
    let q = inputs(n, -3.0, 3.0);
    for (tag, sem) in [("v8_13_6", 0), ("v8_15_9", 1)] {
        println!("-- {tag}");
        if sem == 0 {
            use js_math::v8_13_6 as M;
            time1("exp", M::exp, &e);
            time1("log", M::log, &l);
            time1("log2", M::log2, &l);
            time1("cos", M::cos, &a);
            time1("sin", M::sin, &a);
            time1("acos", M::acos, &u);
            time2("atan2", M::atan2, &a, &q);
            time1("sinh", M::sinh, &e);
            time1("tanh", M::tanh, &q);
        } else {
            use js_math::v8_15_9 as M;
            time1("exp", M::exp, &e);
            time1("log", M::log, &l);
            time1("log2", M::log2, &l);
            time1("cos", M::cos, &a);
            time1("sin", M::sin, &a);
            time1("acos", M::acos, &u);
            time2("atan2", M::atan2, &a, &q);
            time1("sinh", M::sinh, &e);
            time1("tanh", M::tanh, &q);
        }
    }
    println!("-- shared");
    time2("pow", js_math::v8_15_9::pow, &p, &q);
    time2("hypot2", js_math::v8_15_9::hypot2, &a, &q);
    time1("sqrt", js_math::v8_15_9::sqrt, &p);
}
