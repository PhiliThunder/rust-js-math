//! Every recorded line must match the module for that engine, bit for bit.

mod support;

fn run(file: &str, module: &str, lines: usize) {
    let sem = support::all().into_iter().find(|(n, _)| *n == module).unwrap().1;
    let path = format!("tests/vectors/{file}");
    let report = support::check(&std::fs::read_to_string(path).unwrap(), &sem).unwrap();
    assert!(report.ok(), "{file}:\n{}", report.mismatches.join("\n"));
    assert_eq!(report.lines(), lines, "{file}: lines checked");
}

#[test]
fn node_24() {
    run("node_24.jsonl", "v8_13_6", 188_812);
}
#[test]
fn node_24_sort() {
    run("node_24_sort.jsonl", "v8_13_6", 816);
}
#[test]
fn edge_158() {
    run("edge_158.jsonl", "v8_15_8", 126_253);
}
#[test]
fn edge_158_extra() {
    run("edge_158_extra.jsonl", "v8_15_8", 39_040);
}

#[test]
fn edge_159() {
    run("edge_159.jsonl", "v8_15_9", 190_337);
}

/// An incomplete recording must never count as a match.
#[test]
fn incomplete_recordings() {
    let sem = &support::all()[0].1;
    let check = |text: &str| support::check(text, sem);
    for text in [
        "",
        r#"{"$meta":{"host":"node"}}"#,
        r#"{"f":"typedsort","a":["3ff0000000000000"],"o":[]}"#,
        r#"{"f":"typedsort","a":[],"o":["3ff0000000000000"]}"#,
        r#"{"f":"sort","mode":"cons","seed":1,"keys":[1,2],"order":[0],"calls":1}"#,
    ] {
        assert!(!check(text).unwrap().ok(), "{text}");
    }
    let good = r#"{"f":"exp","a":["0000000000000000"],"r":"3ff0000000000000"}"#;
    assert!(check(good).unwrap().ok());
    for bad in [
        r#"{"f":"exp","a":["0000000000000000"]"#,
        r#"{"f":"exp","a":["0000000000000000"]}"#,
        r#"{"f":"exp","a":["\u00fc"],"r":"3ff0000000000000"}"#,
        r#"{"f":"exp","a":[],"r":"3ff0000000000000"}"#,
        r#"{"f":"typedsort","a":[]}"#,
        r#"{"f":"unknown","a":["0000000000000000"],"r":"3ff0000000000000"}"#,
        "hello",
    ] {
        let error = check(&format!("{good}\n{bad}")).err().expect(bad);
        assert!(error.starts_with("line 2 "), "{error}");
    }
}

/// JavaScript looks at the digits only if the number is finite, except in `toFixed`.
#[test]
fn digits_of_nonfinite_numbers() {
    use js_math::v8_13_6::{to_exponential, to_precision};
    for (x, s) in [
        (f64::INFINITY, "Infinity"),
        (f64::NEG_INFINITY, "-Infinity"),
        (f64::NAN, "NaN"),
    ] {
        assert_eq!((to_precision(x, 0).as_str(), to_precision(x, 101).as_str()), (s, s));
        assert_eq!(to_exponential(x, Some(101)), s);
    }
}

/// The software-FMA paths (CPUs without FMA) give the same bits as the hardware ones.
#[test]
fn software_fma_paths() {
    let mut s = 0x1234_5678_9abc_def1u64;
    let mut next = || {
        s ^= s << 13;
        s ^= s >> 7;
        s ^= s << 17;
        s
    };
    for _ in 0..200_000 {
        let u = (next() >> 11) as f64 / 9007199254740992.0;
        let x = u * 50.0 - 25.0;
        assert_eq!(
            js_math::__dev::tanh_soft(x).to_bits(),
            js_math::v8_15_8::tanh(x).to_bits(),
            "tanh({x:e})"
        );
        let (a, b) = (f64::from_bits(next() >> 1), u * 8.0 - 4.0);
        if a.is_finite() && b != 2.0 && b != 0.5 {
            assert_eq!(
                js_math::__dev::pow_soft(a, b).to_bits(),
                js_math::v8_15_8::pow(a, b).to_bits(),
                "pow({a:e}, {b:e})"
            );
        }
    }
}

/// The claims in the README's comparison table.
#[test]
fn readme_table() {
    use js_math::v8_15_9 as js;
    assert_eq!((js::round(-2.5), (-2.5f64).round()), (-2.0, -3.0));
    assert_eq!((js::to_int32(4294967297.0), 4294967297.0f64 as i32), (1, 2147483647));
    assert_eq!(
        (js::to_js_string(1e21), 1e21f64.to_string()),
        ("1e+21".into(), "1000000000000000000000".into())
    );
    assert_eq!((js::to_fixed(2.5, 0), format!("{:.0}", 2.5)), ("3".into(), "2".into()));
    assert_eq!((js::parse_int("12px", 0), "12px".parse::<i32>().is_err()), (12.0, true));
}
