//! Consumer profiles and policy evaluation (ADR-007).
//!
//! A [`Profile`] evaluates domain- or storage-specific subset rules over an immutable [`Lowering`]
//! (the graph-neutral [`Frame`], its [`Provenance`], and universal diagnostics) and emits
//! dot-namespaced [`ProfileDiagnostic`]s that cannot collide with Layer 2's hyphenated codes.

use crate::diagnostic::{LineIndex, RelatedSpan, Severity};
use crate::frame::Frame;
use crate::graph::{classify, GraphClass};
use crate::lower::Lowering;
use crate::provenance::{ArrowFamily, Direction, Provenance, Spelling};
use std::cell::OnceCell;
use std::fmt;
use std::ops::Range;

/// One violation reported by a [`Profile`] (ADR-007 2.2).
///
/// Carries the same shape as [`Diagnostic`](crate::Diagnostic), with a dot-namespaced `code`
/// (such as `pg.unsupported-class` or `rel.no-type`) that cannot collide with Layer 2's catalog.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ProfileDiagnostic {
    /// Stable dot-namespaced code (`<namespace>.<rule>`).
    pub code: String,
    /// Whether the violation makes the document invalid under the profile.
    pub severity: Severity,
    /// Half-open UTF-8 byte span into the original document.
    pub span: Range<usize>,
    /// 1-based line of `span.start`.
    pub line: usize,
    /// 1-based UTF-8 byte column of `span.start`.
    pub column: usize,
    /// Human-readable description of the problem.
    pub message: String,
    /// Human-readable remediation; never empty.
    pub help: String,
    /// Secondary source locations associated with this diagnostic.
    pub related: Vec<RelatedSpan>,
}

impl fmt::Display for ProfileDiagnostic {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let sev = match self.severity {
            Severity::Error => "error",
            Severity::Warning => "warning",
        };
        write!(f, "{}:{}: {sev}[{}]: {}", self.line, self.column, self.code, self.message)
    }
}

/// Inputs and helpers passed to [`Profile::check`].
///
/// Wraps the source text and immutable [`Lowering`] together with a lazily initialized line index
/// so profiles compute 1-based lines and columns in O(log L) without rescanning the document.
pub struct ProfileContext<'a> {
    src: &'a str,
    lowering: &'a Lowering,
    lines: OnceCell<LineIndex>,
}

impl<'a> ProfileContext<'a> {
    /// Create a context for checking `lowering` produced from `src`.
    pub fn new(src: &'a str, lowering: &'a Lowering) -> Self {
        ProfileContext { src, lowering, lines: OnceCell::new() }
    }

    /// The original source text.
    pub fn src(&self) -> &'a str {
        self.src
    }

    /// The full [`Lowering`] (frame, universal diagnostics, and provenance).
    pub fn lowering(&self) -> &'a Lowering {
        self.lowering
    }

    /// The lowered [`Frame`].
    pub fn frame(&self) -> &'a Frame {
        &self.lowering.frame
    }

    /// The syntax-level [`Provenance`].
    pub fn provenance(&self) -> &'a Provenance {
        &self.lowering.provenance
    }

    /// Slice the source text covered by `span`, clamped to `src.len()`.
    pub fn text(&self, span: &Range<usize>) -> &'a str {
        let start = span.start.min(self.src.len());
        let end = span.end.min(self.src.len()).max(start);
        &self.src[start..end]
    }

    /// Build a [`RelatedSpan`] with `line` and `column` derived from `span.start`.
    pub fn related(&self, label: impl Into<String>, span: Range<usize>) -> RelatedSpan {
        let lines = self.lines.get_or_init(|| LineIndex::new(self.src));
        RelatedSpan::new(lines, label, span)
    }

    /// Build a [`ProfileDiagnostic`] with `line` and `column` derived from `span.start`.
    ///
    /// Profile codes must contain a dot (`.`) per ADR-007 2.2.
    pub fn diagnostic(
        &self,
        code: impl Into<String>,
        severity: Severity,
        span: Range<usize>,
        message: impl Into<String>,
        help: impl Into<String>,
    ) -> ProfileDiagnostic {
        let code = code.into();
        debug_assert!(code.contains('.'), "profile diagnostic code {code:?} must be dot-namespaced");
        let lines = self.lines.get_or_init(|| LineIndex::new(self.src));
        let (line, column) = lines.line_col(span.start);
        ProfileDiagnostic {
            code,
            severity,
            span,
            line,
            column,
            message: message.into(),
            help: help.into(),
            related: Vec::new(),
        }
    }
}

/// A consumer subset policy evaluated after lowering (ADR-007 2.1).
pub trait Profile {
    /// The profile's stable lowercase name (e.g. `"property-graph"`).
    fn name(&self) -> &'static str;

    /// Check `ctx` and return every violation found, without mutating the frame or universal diagnostics.
    fn check(&self, ctx: &ProfileContext<'_>) -> Vec<ProfileDiagnostic>;
}

/// The names of built-in profiles accepted by [`builtin`].
pub const BUILTIN_PROFILES: &[&str] = &["property-graph"];

/// Look up a built-in profile by name.
pub fn builtin(name: &str) -> Option<Box<dyn Profile>> {
    match name {
        "property-graph" => Some(Box::new(PropertyGraph)),
        _ => None,
    }
}

/// The built-in `property-graph` reference profile (ADR-007 2.3).
///
/// Enforces a strict property-graph subset:
/// - Only `Node` and `Relationship` derived classes (`pg.unsupported-class`).
/// - Arrow-form relationships only (`pg.bracket-relationship`).
/// - Single-dash (`-`) directed (`->`, `<-`) arrows only (`pg.arrow-family`, `pg.arrow-direction`).
/// - No implicit unresolved references (`pg.unresolved-reference`).
#[derive(Debug, Clone, Copy, Default)]
pub struct PropertyGraph;

impl Profile for PropertyGraph {
    fn name(&self) -> &'static str {
        "property-graph"
    }

    fn check(&self, ctx: &ProfileContext<'_>) -> Vec<ProfileDiagnostic> {
        let frame = ctx.frame();
        let prov = ctx.provenance();
        let classes = classify(frame);
        let mut out = Vec::new();

        for (i, _row) in frame.rows().iter().enumerate().skip(1) {
            let h = i as u32;
            let Some(rp) = prov.row(h) else { continue };
            let class = classes[i];

            match class {
                GraphClass::Node => {
                    if rp.spelling == Spelling::BareReference {
                        out.push(ctx.diagnostic(
                            "pg.unresolved-reference",
                            Severity::Error,
                            rp.span.clone(),
                            "node is referenced without a definition",
                            "Define the node explicitly with labels or properties, such as (a:Label), before referencing it.",
                        ));
                    }
                }
                GraphClass::Relationship => {
                    if rp.spelling == Spelling::Bracket {
                        out.push(ctx.diagnostic(
                            "pg.bracket-relationship",
                            Severity::Error,
                            rp.span.clone(),
                            "relationship is written in bracket form",
                            "Rewrite the relationship using directed arrow syntax, such as (a)-[:TYPE]->(b).",
                        ));
                    } else if let Some(arrow) = &rp.arrow {
                        if arrow.family != ArrowFamily::Single {
                            out.push(ctx.diagnostic(
                                "pg.arrow-family",
                                Severity::Error,
                                arrow.span.clone(),
                                "relationship uses a non-single arrow family",
                                "Use a single-dash directed arrow (`-->` or `<--`) instead of double (`==>`) or squiggle (`~~>`).",
                            ));
                        }
                        if matches!(arrow.direction, Direction::Undirected | Direction::Both) {
                            out.push(ctx.diagnostic(
                                "pg.arrow-direction",
                                Severity::Error,
                                arrow.span.clone(),
                                "relationship is not directed",
                                "Use a directed arrow (`-->` or `<--`) instead of an undirected (`--`) or bidirectional (`<-->`) arrow.",
                            ));
                        }
                    }
                }
                GraphClass::Annotation | GraphClass::Path | GraphClass::SubGraph => {
                    out.push(ctx.diagnostic(
                        "pg.unsupported-class",
                        Severity::Error,
                        rp.span.clone(),
                        format!("{class} is not supported in the property-graph profile"),
                        "Express the document using only nodes and single-hop directed relationships between nodes.",
                    ));
                }
                GraphClass::Frame => {}
            }
        }

        out.sort_by(|a, b| (a.span.start, a.code.as_str()).cmp(&(b.span.start, b.code.as_str())));
        out
    }
}
