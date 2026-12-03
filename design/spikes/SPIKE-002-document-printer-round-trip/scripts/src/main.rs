//! SPIKE-002 harness: print each frame as a document, lower the text, and compare.
//!
//! cargo run --release -- corpus <conformance-dir>
//! cargo run --release -- generated <count>
//! cargo run --release -- values

mod canon;
mod gen;
mod printer;

use gram_frame::{lower, Frame, Severity};
use printer::Mode;
use std::collections::BTreeMap;
use std::fs;
use std::path::{Path, PathBuf};
use std::time::Instant;

#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord)]
enum Verdict {
    Identical,
    Renumbered,
    Different,
    Unprintable,
    ReprintErrors,
}

fn describe(a: &Frame, b: &Frame) -> String {
    let (ra, rb) = (a.rows(), b.rows());
    for i in 0..ra.len().max(rb.len()) {
        if ra.get(i) != rb.get(i) {
            return format!("row {i}: {:?} vs {:?}", ra.get(i), rb.get(i));
        }
    }
    "no difference".into()
}

struct Outcome {
    verdict: Verdict,
    text: String,
    note: String,
    reprinted: Option<Frame>,
}

fn round_trip(f: &Frame, mode: Mode) -> Outcome {
    let text = match printer::print(f, mode) {
        Ok(t) => t,
        Err(e) => return Outcome { verdict: Verdict::Unprintable, text: String::new(), note: e, reprinted: None },
    };
    let low = lower(&text);
    if let Some(d) = low.diagnostics.iter().find(|d| d.severity == Severity::Error) {
        return Outcome { verdict: Verdict::ReprintErrors, text, note: format!("{}: {}", d.code.as_str(), d.message), reprinted: None };
    }
    let g = low.frame;
    if &g == f {
        return Outcome { verdict: Verdict::Identical, text, note: String::new(), reprinted: Some(g) };
    }
    if canon::equivalent(f, &g) {
        Outcome { verdict: Verdict::Renumbered, text, note: describe(f, &g), reprinted: Some(g) }
    } else {
        Outcome { verdict: Verdict::Different, text, note: describe(f, &g), reprinted: Some(g) }
    }
}

fn cases(root: &Path) -> Vec<(String, PathBuf)> {
    let mut out = Vec::new();
    for topic in fs::read_dir(root).unwrap().flatten() {
        if !topic.path().is_dir() {
            continue;
        }
        for case in fs::read_dir(topic.path()).unwrap().flatten() {
            let p = case.path().join("input.gram");
            if p.exists() {
                out.push((format!("{}/{}", topic.file_name().to_string_lossy(), case.file_name().to_string_lossy()), p));
            }
        }
    }
    out.sort();
    out
}

fn tally(label: &str, t: &BTreeMap<Verdict, usize>) {
    let parts: Vec<String> = t.iter().map(|(k, v)| format!("{k:?}={v}")).collect();
    println!("{label}: {}", parts.join(" "));
}

fn corpus(root: &Path) {
    let all = cases(root);
    let mut considered = 0;
    let mut skipped = Vec::new();
    let mut per_mode: BTreeMap<String, BTreeMap<Verdict, usize>> = BTreeMap::new();
    let mut fails: BTreeMap<String, Vec<(String, Outcome, Frame)>> = BTreeMap::new();
    let mut multi_parent = 0;
    for (id, path) in &all {
        let text = fs::read_to_string(path).unwrap();
        let low = lower(&text);
        let had_errors = low.diagnostics.iter().any(|d| d.severity == Severity::Error);
        if had_errors {
            skipped.push(id.clone());
        } else {
            considered += 1;
        }
        let f = low.frame;
        let mut parents = vec![0usize; f.rows().len()];
        for r in f.rows() {
            for &m in &r.members {
                parents[m as usize] += 1;
            }
        }
        if f.rows().iter().enumerate().skip(1).any(|(i, r)| r.id.is_none() && parents[i] != 1 && parents[i] > 1) {
            multi_parent += 1;
        }
        for mode in [Mode::Bracket, Mode::Arrow] {
            let o = round_trip(&f, mode);
            let label = format!("{mode:?}{}", if had_errors { " (frame of an invalid document)" } else { "" });
            *per_mode.entry(label.clone()).or_default().entry(o.verdict.clone()).or_default() += 1;
            if o.verdict != Verdict::Identical {
                fails.entry(label).or_default().push((id.clone(), o, f.clone()));
            }
        }
    }
    println!("cases: {} without errors {} with errors {}", all.len(), considered, skipped.len());
    println!("frames with an anonymous row of several parents: {multi_parent}");
    for (m, t) in &per_mode {
        tally(m, t);
    }
    for (m, list) in &fails {
        println!("\n--- {m}: {} not identical", list.len());
        for (id, o, f) in list {
            println!("{id}: {:?}", o.verdict);
            println!("  note: {}", o.note.chars().take(300).collect::<String>());
            println!("  printed: {:?}", o.text);
            let _ = f;
        }
    }
}

fn from_documents(rng: &mut gen::Rng) -> Frame {
    documents(rng, false)
}

fn from_documents_reordered(rng: &mut gen::Rng) -> Frame {
    documents(rng, true)
}

fn documents(rng: &mut gen::Rng, reorder: bool) -> Frame {
    loop {
        let doc = gen::gen_document(rng, reorder);
        let low = lower(&doc);
        if !low.diagnostics.iter().any(|d| d.severity == Severity::Error) {
            return low.frame;
        }
        // A document with errors is skipped, and counted.
        SKIPPED.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
    }
}

static SKIPPED: std::sync::atomic::AtomicUsize = std::sync::atomic::AtomicUsize::new(0);

fn generated(count: usize) {
    for (flavor, make) in [
        ("from-documents", from_documents as fn(&mut gen::Rng) -> Frame),
        ("from-documents-reordered", from_documents_reordered as fn(&mut gen::Rng) -> Frame),
        ("structured", gen::gen_structured as fn(&mut gen::Rng) -> Frame),
        ("shuffled", gen::gen_shuffled),
    ] {
        let mut rng = gen::Rng(0x9E3779B97F4A7C15);
        let mut per_mode: BTreeMap<String, BTreeMap<Verdict, usize>> = BTreeMap::new();
        let mut unprint: BTreeMap<String, usize> = BTreeMap::new();
        let mut stable = 0usize;
        let mut stable_checked = 0usize;
        let mut modes_differ = 0usize;
        let mut shown: BTreeMap<String, usize> = BTreeMap::new();
        let mut t_eq = 0u128;
        let mut t_canon = 0u128;
        let mut rows_total = 0usize;
        for _ in 0..count {
            let f = make(&mut rng);
            if !f.validate().is_empty() {
                continue;
            }
            rows_total += f.rows().len();
            let mut outs = Vec::new();
            for mode in [Mode::Bracket, Mode::Arrow] {
                let o = round_trip(&f, mode);
                *per_mode.entry(format!("{mode:?}")).or_default().entry(o.verdict.clone()).or_default() += 1;
                if o.verdict == Verdict::Unprintable {
                    *unprint.entry(o.note.chars().filter(|c| !c.is_ascii_digit()).collect::<String>()).or_default() += 1;
                }
                let key = format!("{flavor}/{mode:?}/{:?}", o.verdict);
                let seen = shown.entry(key.clone()).or_default();
                if std::env::var("SHOW").map(|v| v == format!("{:?}", o.verdict)).unwrap_or(false) && format!("{mode:?}") == std::env::var("MODE").unwrap_or_else(|_| "Arrow".into()) && flavor == std::env::var("FLAVOR").unwrap_or_default() && *seen < 6 {
                    *seen += 1;
                    println!("[{key}] table:");
                    for (i, r) in f.rows().iter().enumerate() {
                        println!("   {i}: id={:?} labels={:?} members={:?}", r.id, r.labels, r.members);
                    }
                    println!("   printed: {:?}", o.text);
                    if let Some(g) = &o.reprinted {
                        for (i, r) in g.rows().iter().enumerate() {
                            println!("   -> {i}: id={:?} labels={:?} members={:?}", r.id, r.labels, r.members);
                        }
                    }
                } else if o.verdict != Verdict::Identical && o.verdict != Verdict::Renumbered && *seen < 2 {
                    *seen += 1;
                    println!("[{key}] printed {:?}\n   {}", o.text, o.note.chars().take(400).collect::<String>());
                }
                if let Some(g) = &o.reprinted {
                    // A second trip from the lowered frame must be stable: the lowered frame is in the image of lowering.
                    stable_checked += 1;
                    let o2 = round_trip(g, mode);
                    if o2.verdict == Verdict::Identical {
                        stable += 1;
                    } else if std::env::var("SHOWSECOND").is_ok() {
                        println!("[second trip {:?}, {flavor}/{mode:?}] first printing: {:?}", o2.verdict, o.text);
                        for (i, r) in g.rows().iter().enumerate() {
                            println!("   {i}: id={:?} labels={:?} members={:?}", r.id, r.labels, r.members);
                        }
                        println!("   second printing: {:?}\n   note: {}", o2.text, o2.note.chars().take(300).collect::<String>());
                    }
                    let t = Instant::now();
                    let _ = f == *g;
                    t_eq += t.elapsed().as_nanos();
                    let t = Instant::now();
                    let _ = canon::equivalent(&f, g);
                    t_canon += t.elapsed().as_nanos();
                }
                outs.push(o);
            }
            if let (Some(a), Some(b)) = (&outs[0].reprinted, &outs[1].reprinted) {
                if !canon::equivalent(a, b) {
                    modes_differ += 1;
                }
            }
        }
        println!("\n=== {flavor}: {count} frames, {rows_total} rows, documents skipped for errors so far: {}", SKIPPED.load(std::sync::atomic::Ordering::Relaxed));
        for (m, t) in &per_mode {
            tally(m, t);
        }
        println!("unprintable reasons: {unprint:?}");
        println!("second trip identical (lowered frame is a fixed point): {stable}/{stable_checked}");
        println!("bracket and arrow printings that lower to inequivalent frames: {modes_differ}");
        println!("compare cost: handle-exact {} ns total, canonical {} ns total over {stable_checked} comparisons", t_eq, t_canon);
    }
}

fn values() {
    use gram_value::Value;
    let mut rng = gen::Rng(0xDEADBEEFCAFEF00D);
    let (mut ok, mut bad) = (0, 0);
    let mut shown = 0;
    for _ in 0..20000 {
        let props = gen::gen_props(&mut rng);
        if props.is_empty() {
            continue;
        }
        let row = gram_frame::Row { id: Some("n".into()), labels: vec![], props: props.clone(), members: vec![] };
        let rec = match Value::Map(props.clone()).to_text_in(gram_value::Context::Record) {
            Ok(t) => t,
            Err(_) => continue,
        };
        let _ = row;
        let low = lower(&format!("(n {rec})"));
        let back = low.frame.rows().get(1).map(|r| r.props.clone());
        if low.diagnostics.is_empty() && back.as_ref() == Some(&props) {
            ok += 1;
        } else {
            bad += 1;
            if shown < 5 {
                shown += 1;
                println!("value mismatch: {rec}\n  diags {:?}\n  back {:?}", low.diagnostics.iter().map(|d| d.code.as_str()).collect::<Vec<_>>(), back);
            }
        }
    }
    println!("values: {ok} survive, {bad} do not");
}

fn main() {
    let args: Vec<String> = std::env::args().collect();
    match args.get(1).map(String::as_str) {
        Some("corpus") => corpus(Path::new(&args[2])),
        Some("generated") => generated(args.get(2).and_then(|s| s.parse().ok()).unwrap_or(5000)),
        Some("values") => values(),
        _ => eprintln!("usage: corpus <dir> | generated <n> | values"),
    }
}
