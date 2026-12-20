//! Reads the files tools/record.js writes and compares them with js-math (used by the tests and by examples/check.rs).

use std::collections::BTreeMap;

// ---------------------------------------------------------------- tiny JSON (flat objects only)
#[derive(Debug, Clone)]
enum J {
    S(String),
    N(f64),
    A(Vec<J>),
}

type Fields = Vec<(String, J)>;

/// Every method gives `None` where the text is not what tools/record.js writes.
struct P<'a> {
    s: &'a str,
    i: usize,
}

impl P<'_> {
    /// The next byte after white space.
    fn peek(&mut self) -> Option<u8> {
        let rest = &self.s[self.i..];
        self.i += rest.len() - rest.trim_start().len();
        self.s.as_bytes().get(self.i).copied()
    }
    fn expect(&mut self, c: u8) -> Option<()> {
        (self.peek()? == c).then(|| self.i += 1)
    }
    /// `item`, separated by commas, up to `close`.
    fn list<T>(&mut self, close: u8, mut item: impl FnMut(&mut Self) -> Option<T>) -> Option<Vec<T>> {
        let mut v = Vec::new();
        if self.peek()? == close {
            self.i += 1;
            return Some(v);
        }
        loop {
            v.push(item(self)?);
            match self.peek()? {
                b',' => self.i += 1,
                c if c == close => {
                    self.i += 1;
                    return Some(v);
                }
                _ => return None,
            }
        }
    }
    fn object(&mut self) -> Option<Fields> {
        self.expect(b'{')?;
        self.list(b'}', |p| {
            let key = p.string()?;
            p.expect(b':')?;
            Some((key, p.value()?))
        })
    }
    fn value(&mut self) -> Option<J> {
        match self.peek()? {
            b'[' => {
                self.i += 1;
                self.list(b']', |p| p.value()).map(J::A)
            }
            b'"' => self.string().map(J::S),
            _ => {
                let rest = &self.s[self.i..];
                let end = rest.find(|c| !"+-0123456789.eE".contains(c)).unwrap_or(rest.len());
                self.i += end;
                rest[..end].parse().ok().map(J::N)
            }
        }
    }
    fn string(&mut self) -> Option<String> {
        self.expect(b'"')?;
        let mut out = String::new();
        loop {
            let c = self.s[self.i..].chars().next()?;
            self.i += c.len_utf8();
            match c {
                '"' => return Some(out),
                '\\' => {
                    let e = self.s[self.i..].chars().next()?;
                    self.i += e.len_utf8();
                    out.push(match e {
                        'n' => '\n',
                        't' => '\t',
                        'r' => '\r',
                        'b' => '\u{8}',
                        'f' => '\u{c}',
                        'u' => {
                            let h = self.s.get(self.i..self.i + 4)?;
                            self.i += 4;
                            // a lone surrogate is as good as any other character that is no digit
                            char::from_u32(u32::from_str_radix(h, 16).ok()?).unwrap_or(char::REPLACEMENT_CHARACTER)
                        }
                        e => e,
                    });
                }
                c => out.push(c),
            }
        }
    }
}

fn parse(line: &str) -> Option<Fields> {
    let mut p = P { s: line, i: 0 };
    let o = p.object()?;
    p.peek().is_none().then_some(o)
}

fn get<'a>(o: &'a Fields, k: &str) -> Option<&'a J> {
    o.iter().find(|(kk, _)| kk == k).map(|(_, v)| v)
}
fn s<'a>(o: &'a Fields, k: &str) -> Option<&'a str> {
    match get(o, k)? {
        J::S(s) => Some(s),
        _ => None,
    }
}
fn n(o: &Fields, k: &str) -> Option<f64> {
    match get(o, k)? {
        J::N(x) => Some(*x),
        _ => None,
    }
}
fn bits(h: &str) -> Option<u64> {
    u64::from_str_radix(h, 16).ok()
}
/// A list of bit patterns.
fn hex_list(o: &Fields, k: &str) -> Option<Vec<u64>> {
    match get(o, k)? {
        J::A(v) => v
            .iter()
            .map(|x| match x {
                J::S(h) => bits(h),
                _ => None,
            })
            .collect(),
        _ => None,
    }
}
fn args(o: &Fields) -> Option<Vec<f64>> {
    Some(hex_list(o, "a")?.into_iter().map(f64::from_bits).collect())
}
fn nums(o: &Fields, k: &str) -> Option<Vec<f64>> {
    match get(o, k)? {
        J::A(v) => v
            .iter()
            .map(|x| match x {
                J::N(h) => Some(*h),
                _ => None,
            })
            .collect(),
        _ => None,
    }
}

// ---------------------------------------------------------------- per-semantics dispatch
type SortBy = fn(&mut [(i64, usize)], &mut dyn FnMut(&(i64, usize), &(i64, usize)) -> f64);

#[allow(clippy::type_complexity)]
pub struct Sem {
    f1: fn(&str) -> Option<fn(f64) -> f64>,
    f2: fn(&str) -> Option<fn(f64, f64) -> f64>,
    hypot: fn(&[f64]) -> f64,
    tostring: fn(f64) -> String,
    tofixed: fn(f64, u32) -> String,
    toexponential: fn(f64, Option<u32>) -> String,
    toprecision: fn(f64, u32) -> String,
    toradix: fn(f64, u32) -> String,
    number: fn(&str) -> f64,
    parsefloat: fn(&str) -> f64,
    parseint: fn(&str, i32) -> f64,
    typedsort: fn(&mut [f64]),
    typedsortf32: fn(&mut [f32]),
    typedsortby: SortBy,
    sumprecise: Option<fn(&[f64]) -> f64>,
    sort: SortBy,
}

macro_rules! sem {
    ($m:ident, $sumprecise:expr) => {{
        use js_math::$m as M;
        fn f1(f: &str) -> Option<fn(f64) -> f64> {
            Some(match f {
                "exp" => M::exp,
                "log" => M::log,
                "log2" => M::log2,
                "log10" => M::log10,
                "log1p" => M::log1p,
                "expm1" => M::expm1,
                "sin" => M::sin,
                "cos" => M::cos,
                "tan" => M::tan,
                "atan" => M::atan,
                "asin" => M::asin,
                "acos" => M::acos,
                "sinh" => M::sinh,
                "cosh" => M::cosh,
                "tanh" => M::tanh,
                "cbrt" => M::cbrt,
                "acosh" => M::acosh,
                "asinh" => M::asinh,
                "atanh" => M::atanh,
                "sign" => M::sign,
                "abs" => M::abs,
                "f16round" => M::f16round,
                "clz32" => |x| M::clz32(x) as f64,
                "sqrt" => M::sqrt,
                "round" => M::round,
                "fround" => M::fround,
                "floor" => M::floor,
                "ceil" => M::ceil,
                "trunc" => M::trunc,
                "toint32" => |x| M::to_int32(x) as f64,
                "touint32" => |x| M::to_uint32(x) as f64,
                _ => return None,
            })
        }
        fn f2(f: &str) -> Option<fn(f64, f64) -> f64> {
            Some(match f {
                "pow" | "powop" => M::pow,
                "atan2" => M::atan2,
                "hypot2" => |a, b| M::hypot(&[a, b]),
                "imul" => |a, b| M::imul(a, b) as f64,
                "fmod" => M::rem,
                "max" => M::max,
                "min" => M::min,
                _ => return None,
            })
        }
        fn sort(v: &mut [(i64, usize)], c: &mut dyn FnMut(&(i64, usize), &(i64, usize)) -> f64) {
            M::sort_by(v, |a, b| c(a, b))
        }
        Sem {
            f1,
            f2,
            hypot: M::hypot,
            tostring: M::to_js_string,
            tofixed: M::to_fixed,
            toexponential: M::to_exponential,
            toprecision: M::to_precision,
            toradix: M::to_string_radix,
            number: M::parse_number,
            parsefloat: M::parse_float,
            parseint: M::parse_int,
            typedsort: M::typed_sort,
            typedsortf32: M::typed_sort,
            typedsortby: |v, c| M::typed_sort_by(v, |a, b| c(a, b)),
            sumprecise: $sumprecise,
            sort,
        }
    }};
}

fn seq(seed: i64, calls: i64) -> i32 {
    // tools/record.js: h = imul(seed ^ calls, 0x9e3779b1); h ^= h >>> 15; h = imul(h, 0x85ebca6b); h ^= h >>> 13
    let mut h = ((seed ^ calls) as i32).wrapping_mul(0x9e3779b1u32 as i32);
    h ^= ((h as u32) >> 15) as i32;
    h = h.wrapping_mul(0x85ebca6bu32 as i32);
    h ^= ((h as u32) >> 13) as i32;
    h
}

/// Bit equality. Which NaN an invalid operation gives is up to the CPU, so NaN bits are only compared on x86-64.
fn same_bits(a: f64, b: f64) -> bool {
    a.to_bits() == b.to_bits() || (!cfg!(target_arch = "x86_64") && a.is_nan() && b.is_nan())
}

/// Every behaviour the crate has, by module name.
pub fn all() -> [(&'static str, Sem); 3] {
    [
        ("v8_13_6", sem!(v8_13_6, None)),
        ("v8_15_8", sem!(v8_15_8, Some(js_math::v8_15_8::sum_precise))),
        ("v8_15_9", sem!(v8_15_9, Some(js_math::v8_15_9::sum_precise))),
    ]
}

/// Per function: (matching lines, all lines), and the first mismatches.
pub struct Report {
    pub stats: BTreeMap<String, (usize, usize)>,
    pub mismatches: Vec<String>,
}

impl Report {
    pub fn lines(&self) -> usize {
        self.stats.values().map(|(_, all)| all).sum()
    }
    /// Every line matches, and there was at least one.
    pub fn ok(&self) -> bool {
        self.lines() > 0 && self.stats.values().all(|(same, all)| same == all)
    }
}

/// Check every recorded line of `text` (the output of tools/record.js) against one behaviour.
/// A line that tools/record.js cannot have written is an error.
pub fn check(text: &str, sem: &Sem) -> Result<Report, String> {
    let mut mismatches = Vec::new();
    let mut stats: BTreeMap<String, (usize, usize)> = BTreeMap::new();
    for (i, line) in text.lines().enumerate() {
        if line.trim().is_empty() || line.starts_with("{\"$meta\"") {
            continue;
        }
        let short = || line.chars().take(300).collect::<String>();
        let (f, ok, got) = parse(line)
            .and_then(|o| check_line(&o, sem))
            .ok_or_else(|| format!("line {} is not a line of tools/record.js: {}", i + 1, short()))?;
        let (same, all) = stats.entry(f).or_insert((0, 0));
        *all += 1;
        if ok {
            *same += 1;
        } else if *all - *same <= 3 {
            mismatches.push(format!("{}\n    js-math: {got}", short()));
        }
    }
    Ok(Report { stats, mismatches })
}

/// The function's name, whether the crate gives the recorded result, and what it gives.
fn check_line(o: &Fields, sem: &Sem) -> Option<(String, bool, String)> {
    let f = s(o, "f")?.to_string();
    let number = |g: f64| {
        Some((
            same_bits(g, f64::from_bits(bits(s(o, "r")?)?)),
            format!("{:016x}", g.to_bits()),
        ))
    };
    let text = |g: String| Some((g == s(o, "s")?, g));
    let sorted = |g: Vec<u64>| Some((g == hex_list(o, "o")?, format!("{g:x?}")));
    let (ok, got) = match f.as_str() {
        "tostring" => text((sem.tostring)(*args(o)?.first()?)),
        "tofixed" => text((sem.tofixed)(*args(o)?.first()?, n(o, "d")? as u32)),
        "toexponential" => {
            let d = n(o, "d")?;
            text((sem.toexponential)(*args(o)?.first()?, (d >= 0.0).then_some(d as u32)))
        }
        "toprecision" => text((sem.toprecision)(*args(o)?.first()?, n(o, "d")? as u32)),
        "toradix" => text((sem.toradix)(*args(o)?.first()?, n(o, "d")? as u32)),
        "number" => number((sem.number)(s(o, "s")?)),
        "parsefloat" => number((sem.parsefloat)(s(o, "s")?)),
        "parseint" => number((sem.parseint)(s(o, "s")?, n(o, "d")? as i32)),
        "hypot" | "hypot3" => number((sem.hypot)(&args(o)?)),
        // The elements are only moved, so their bits stay the same on every CPU.
        "typedsort" => {
            let mut v = args(o)?;
            (sem.typedsort)(&mut v);
            sorted(v.iter().map(|x| x.to_bits()).collect())
        }
        "typedsortf32" => {
            let mut v: Vec<f32> = hex_list(o, "a")?.iter().map(|x| f32::from_bits(*x as u32)).collect();
            (sem.typedsortf32)(&mut v);
            sorted(v.iter().map(|x| x.to_bits() as u64).collect())
        }
        "sumprecise" => match sem.sumprecise {
            Some(sum) => number(sum(&args(o)?)),
            None => Some((false, "not in this version".to_string())),
        },
        "sort" => check_sort(o, sem.sort),
        "typedsortby" => check_sort(o, sem.typedsortby),
        _ => match args(o)?[..] {
            [x] => number((sem.f1)(&f)?(x)),
            [x, y] => number((sem.f2)(&f)?(x, y)),
            _ => None,
        },
    }?;
    Some((f, ok, got))
}

/// The order, the number of comparator calls and, where recorded, a hash of which elements were compared when.
fn check_sort(o: &Fields, sort: SortBy) -> Option<(bool, String)> {
    let (seed, mode) = (n(o, "seed")? as i64, s(o, "mode")?);
    let mut v: Vec<(i64, usize)> = nums(o, "keys")?
        .iter()
        .enumerate()
        .map(|(i, k)| (*k as i64, i))
        .collect();
    let (mut calls, mut trace) = (0i64, 0i32);
    sort(&mut v, &mut |x, y| {
        trace = (trace ^ (x.1 * 8192 + y.1) as i32).wrapping_mul(0x0100_0193) ^ ((trace as u32) >> 15) as i32;
        calls += 1;
        match mode {
            "nan" if calls % 7 == 0 => f64::NAN,
            "rand" => ((seq(seed, calls - 1) % 3) - 1) as f64, // JS % keeps the dividend's sign, as Rust's
            _ => (x.0 - y.0) as f64,
        }
    });
    let same_order = nums(o, "order")? == v.iter().map(|p| p.1 as f64).collect::<Vec<_>>();
    let want_calls = n(o, "calls")? as i64;
    let same_trace = get(o, "trace").is_none() || n(o, "trace")? as i32 == trace;
    Some((
        same_order && calls == want_calls && same_trace,
        format!("calls {calls} (want {want_calls}), order equal {same_order}, same calls {same_trace}"),
    ))
}
