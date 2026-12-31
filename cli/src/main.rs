//! The `gram-frame` command: check gram files with the frame's rules and inspect the frames they lower to.
//! Behavior is specified by ADR-006.

mod input;
mod position;
mod print;
mod skill;

use std::path::PathBuf;
use std::process::ExitCode;

use clap::{Args, Parser, Subcommand, ValueEnum};
use gram_diagnostics::{Diagnostic, Position, Range, Severity};
use gram_frame::{lower, profile, Lowering, Profile, ProfileContext};
use input::Source;
use position::LineIndex;
use serde_json::json;

#[derive(Parser)]
#[command(name = "gram-frame", version, about = "Check gram files and inspect their frames")]
struct Cli {
    #[command(subcommand)]
    command: Command,
}

#[derive(Subcommand)]
enum Command {
    /// Report the diagnostics of the frame's rules
    Check(CheckArgs),
    /// Print the frame a document lowers to
    Table(TableArgs),
    /// Install, list, check or remove the agent skill
    Skill(skill::SkillArgs),
}

#[derive(Args)]
struct Inputs {
    /// Files, or directories searched for *.gram (omit to read standard input)
    paths: Vec<PathBuf>,
    /// Use an inline gram expression
    #[arg(short = 'e', long = "expression", conflicts_with = "paths")]
    expression: Option<String>,
    /// Treat warnings as errors (the exit status only)
    #[arg(long)]
    strict: bool,
    /// Run a built-in profile after lowering (repeatable, e.g. --profile property-graph)
    #[arg(long = "profile")]
    profiles: Vec<String>,
}

#[derive(Args)]
struct CheckArgs {
    #[command(flatten)]
    inputs: Inputs,
    /// Output diagnostics as JSON
    #[arg(long)]
    json: bool,
}

#[derive(Clone, Copy, PartialEq, ValueEnum)]
enum Format {
    Text,
    Gram,
    Json,
}

#[derive(Args)]
struct TableArgs {
    #[command(flatten)]
    inputs: Inputs,
    /// Output format
    #[arg(long, value_enum, default_value = "text")]
    format: Format,
    /// Add the derived graph class column (text and json)
    #[arg(long)]
    graph: bool,
    /// Add the provenance columns (text and json)
    #[arg(long)]
    provenance: bool,
}

/// What a run found, to choose the exit status.
#[derive(Default)]
struct Outcome {
    errors: bool,
    any: bool,
    input_failed: bool,
    malformed: bool,
}

impl Outcome {
    fn code(&self, strict: bool) -> ExitCode {
        ExitCode::from(if self.malformed {
            3
        } else if self.input_failed {
            2
        } else if self.errors || (strict && self.any) {
            1
        } else {
            0
        })
    }
}

fn tool() -> String {
    format!("gram-frame/{}", env!("CARGO_PKG_VERSION"))
}

struct Report {
    code: String,
    severity: gram_frame::Severity,
    span: std::ops::Range<usize>,
    message: String,
    help: String,
    focus: Option<std::ops::Range<usize>>,
    related: Vec<gram_frame::RelatedSpan>,
    dropped: Option<gram_frame::Spelling>,
}

fn resolve_profiles(names: &[String]) -> Result<Vec<Box<dyn Profile>>, ExitCode> {
    let mut out = Vec::with_capacity(names.len());
    for name in names {
        match profile::builtin(name) {
            Some(p) => out.push(p),
            None => {
                eprintln!(
                    "gram-frame: unknown profile: '{name}' (valid profiles: {})",
                    profile::BUILTIN_PROFILES.join(", ")
                );
                return Err(ExitCode::from(2));
            }
        }
    }
    Ok(out)
}

/// Lower a document, check table invariants, and run any selected profiles.
fn lower_checked(src: &Source, profiles: &[Box<dyn Profile>], outcome: &mut Outcome) -> (Lowering, Vec<Report>) {
    let low = lower(&src.text);
    let violations = low.frame.validate();
    if !violations.is_empty() {
        eprintln!("gram-frame: internal error: the frame for {} is malformed: {violations:?}", src.path);
        outcome.malformed = true;
    }
    let mut reports: Vec<Report> = low
        .diagnostics
        .iter()
        .map(|d| Report {
            code: d.code.as_str().to_string(),
            severity: d.severity,
            span: d.span.clone(),
            message: d.message.clone(),
            help: d.help.clone(),
            focus: d.focus_span.clone(),
            related: d.related.clone(),
            dropped: d.dropped,
        })
        .collect();
    if !profiles.is_empty() {
        let ctx = ProfileContext::new(&src.text, &low);
        for p in profiles {
            for d in p.check(&ctx) {
                reports.push(Report {
                    code: d.code,
                    severity: d.severity,
                    span: d.span,
                    message: d.message,
                    help: d.help,
                    focus: None,
                    related: d.related,
                    dropped: None,
                });
            }
        }
        reports.sort_by(|a, b| (a.span.start, a.code.as_str()).cmp(&(b.span.start, b.code.as_str())));
    }
    for r in &reports {
        outcome.any = true;
        outcome.errors |= r.severity == gram_frame::Severity::Error;
    }
    (low, reports)
}

fn severity(s: gram_frame::Severity) -> &'static str {
    match s {
        gram_frame::Severity::Error => "error",
        gram_frame::Severity::Warning => "warning",
    }
}

/// Each diagnostic as `path:line:column: severity[code]: message`, then its help and any related locations on
/// indented lines.
fn lines(src: &Source, reports: &[Report]) -> Vec<String> {
    let index = LineIndex::new(&src.text);
    reports
        .iter()
        .map(|d| {
            let p = index.locate(d.span.start);
            let mut text = format!(
                "{}:{}:{}: {}[{}]: {}\n  help: {}",
                src.path,
                p.line + 1,
                p.chars + 1,
                severity(d.severity),
                d.code,
                d.message,
                d.help
            );
            for r in &d.related {
                let q = index.locate(r.span.start);
                text.push_str(&format!("\n  related: {}:{}:{}: {}", src.path, q.line + 1, q.chars + 1, r.label));
            }
            text
        })
        .collect()
}

/// The diagnostics as `gram lint --json` writes them, with the fields only `gram-frame` has (`focus_range`,
/// `related`, `dropped`) added after the shared ones where a diagnostic has them.
fn lsp_diagnostics(src: &Source, reports: &[Report]) -> Vec<serde_json::Value> {
    let index = LineIndex::new(&src.text);
    let at = |offset| {
        let p = index.locate(offset);
        Position { line: p.line as u32, character: p.utf16 as u32 }
    };
    let range = |r: &std::ops::Range<usize>| Range { start: at(r.start), end: at(r.end) };
    reports
        .iter()
        .map(|d| {
            let base = Diagnostic {
                severity: match d.severity {
                    gram_frame::Severity::Error => Severity::Error,
                    gram_frame::Severity::Warning => Severity::Warning,
                },
                rule: d.code.clone(),
                message: d.message.clone(),
                range: range(&d.span),
                code: Some(d.code.clone()),
                help: Some(d.help.clone()),
            };
            let mut v = serde_json::to_value(&base).expect("a diagnostic serializes");
            if let Some(f) = &d.focus {
                v["focus_range"] = serde_json::to_value(range(f)).expect("a range serializes");
            }
            if !d.related.is_empty() {
                v["related"] = serde_json::Value::Array(
                    d.related.iter().map(|r| json!({"message": r.label, "range": range(&r.span)})).collect(),
                );
            }
            if let Some(sp) = d.dropped {
                v["dropped"] = json!(sp.as_str());
            }
            v
        })
        .collect()
}

fn check(args: CheckArgs) -> ExitCode {
    let profiles = match resolve_profiles(&args.inputs.profiles) {
        Ok(p) => p,
        Err(code) => return code,
    };
    let mut outcome = Outcome::default();
    let sources = input::collect(&args.inputs.paths, args.inputs.expression.as_deref(), &mut outcome.input_failed);
    let mut files = Vec::new();
    for src in &sources {
        let (_low, reports) = lower_checked(src, &profiles, &mut outcome);
        if args.json {
            files.push(json!({"path": src.path, "diagnostics": lsp_diagnostics(src, &reports)}));
        } else {
            for line in lines(src, &reports) {
                println!("{line}");
            }
        }
    }
    if args.json {
        let result = json!({"schema_version": 1, "tool": tool(), "files": files});
        println!("{}", serde_json::to_string_pretty(&result).expect("diagnostics serialize"));
    }
    outcome.code(args.inputs.strict)
}

fn table(args: TableArgs) -> ExitCode {
    let profiles = match resolve_profiles(&args.inputs.profiles) {
        Ok(p) => p,
        Err(code) => return code,
    };
    let mut outcome = Outcome::default();
    let sources = input::collect(&args.inputs.paths, args.inputs.expression.as_deref(), &mut outcome.input_failed);
    if args.format == Format::Gram && sources.len() > 1 {
        eprintln!("gram-frame: --format gram prints one frame, but {} documents were given", sources.len());
        return ExitCode::from(2);
    }
    let mut json_files = Vec::new();
    for src in &sources {
        let (low, reports) = lower_checked(src, &profiles, &mut outcome);
        for line in lines(src, &reports) {
            eprintln!("{line}");
        }
        let rendered = match args.format {
            Format::Gram => print::gram(&low.frame).map(|t| print!("{t}")),
            Format::Text => print::text(&low, args.graph, args.provenance).map(|t| {
                println!("==> {} <==", src.path);
                print!("{t}");
            }),
            Format::Json => print::json_rows(&low, args.graph, args.provenance).map(|rows| {
                let mut file = json!({"path": src.path, "rows": rows});
                if args.provenance {
                    file["string_spans"] = json!(low.provenance.string_spans().iter().map(|r| [r.start, r.end]).collect::<Vec<_>>());
                    file["comment_spans"] = json!(low.provenance.comment_spans().iter().map(|r| [r.start, r.end]).collect::<Vec<_>>());
                }
                json_files.push(file);
            }),
        };
        if let Err(e) = rendered {
            eprintln!("gram-frame: {}: {e}", src.path);
            return ExitCode::from(2);
        }
    }
    if args.format == Format::Json {
        let out = json!({"schema_version": 1, "tool": tool(), "files": json_files});
        println!("{}", serde_json::to_string_pretty(&out).expect("rows serialize"));
    }
    outcome.code(args.inputs.strict)
}

fn main() -> ExitCode {
    match Cli::parse().command {
        Command::Check(a) => check(a),
        Command::Table(a) => table(a),
        Command::Skill(a) => match skill::run(a) {
            Ok(code) => ExitCode::from(code),
            Err((code, message)) => {
                eprintln!("{message}");
                ExitCode::from(code)
            }
        },
    }
}
