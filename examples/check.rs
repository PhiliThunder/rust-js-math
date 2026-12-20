//! Which V8 behaviour does a recording match?
//!
//! node tools/record.js out.jsonl
//! cargo run --release --example check -- out.jsonl

#[path = "../tests/support/mod.rs"]
mod support;

fn stop(message: &str) -> ! {
    eprintln!("{message}");
    std::process::exit(2)
}

fn main() {
    let path = std::env::args().nth(1).expect("usage: check <recording.jsonl>");
    let text = std::fs::read_to_string(&path).expect("cannot read the recording");
    if let Some(meta) = text.lines().next().filter(|l| l.contains("$meta")) {
        println!("{meta}\n");
    }
    let reports: Vec<_> = support::all()
        .iter()
        .map(|(name, sem)| {
            let report = support::check(&text, sem).unwrap_or_else(|e| stop(&format!("{path}: {e}")));
            (*name, report)
        })
        .collect();
    if reports[0].1.lines() == 0 {
        stop(&format!("{path}: no recorded results in this file"));
    }
    println!("Lines that differ, per module:\n");
    print!("{:10} {:>7}", "function", "lines");
    for (name, _) in &reports {
        print!(" {name:>9}");
    }
    println!();
    for (f, (_, total)) in &reports[0].1.stats {
        print!("{f:10} {total:>7}");
        for (_, r) in &reports {
            let (same, all) = r.stats[f];
            print!(
                " {:>9}",
                if same == all {
                    "-".to_string()
                } else {
                    (all - same).to_string()
                }
            );
        }
        println!();
    }
    println!();
    for (name, r) in &reports {
        println!(
            "{name}: {}",
            if r.ok() { "every line matches" } else { "does not match" }
        );
    }
    if !reports.iter().any(|(_, r)| r.ok()) {
        let differing = |r: &support::Report| r.stats.values().map(|(p, t)| t - p).sum::<usize>();
        let (name, best) = reports.iter().min_by_key(|(_, r)| differing(r)).unwrap();
        println!(
            "\nFirst mismatches of the closest, {name}:\n{}",
            best.mismatches.join("\n")
        );
        std::process::exit(1);
    }
}
