//! Diagnostics (ADR-003): what went wrong, where, and whether the document is still valid.

use crate::provenance::Spelling;
use std::fmt;
use std::ops::Range;

/// Whether a diagnostic makes the document invalid.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Severity {
    /// The document is invalid.
    Error,
    /// The document is valid.
    Warning,
}

/// The stable code of a diagnostic: the catalog of ADR-003 2.2.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Code {
    /// The syntax tree has an `ERROR` node.
    SyntaxError,
    /// The syntax tree has a `MISSING` node.
    MissingToken,
    /// An identifier is defined a second time; the later definition is dropped.
    DuplicateDefinition,
    /// A record or map value repeats a key.
    DuplicateKey,
    /// A bare-identifier member has no definition.
    UnresolvedMember,
    /// A row contains itself through its members.
    ContainmentCycle,
    /// A bare arrow restates a relationship but names different endpoints.
    EndpointConflict,
    /// A node reference has no definition; an implicit node was created.
    UnresolvedReference,
    /// A property value that `gram-value` rejects (an invalid tag, a malformed range, ...).
    InvalidValue,
    /// A pattern is nested more than [`MAX_NESTING_DEPTH`](crate::MAX_NESTING_DEPTH) levels deep (ADR-010).
    NestingTooDeep,
}

impl Code {
    /// The code as written in diagnostics and conformance files.
    pub fn as_str(self) -> &'static str {
        match self {
            Code::SyntaxError => "syntax-error",
            Code::MissingToken => "missing-token",
            Code::DuplicateDefinition => "duplicate-definition",
            Code::DuplicateKey => "duplicate-key",
            Code::UnresolvedMember => "unresolved-member",
            Code::ContainmentCycle => "containment-cycle",
            Code::EndpointConflict => "endpoint-conflict",
            Code::UnresolvedReference => "unresolved-reference",
            Code::InvalidValue => "invalid-value",
            Code::NestingTooDeep => "nesting-too-deep",
        }
    }

    /// The severity every diagnostic with this code carries.
    pub fn severity(self) -> Severity {
        match self {
            Code::UnresolvedReference => Severity::Warning,
            _ => Severity::Error,
        }
    }
}

impl fmt::Display for Code {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.as_str())
    }
}

/// A secondary source location associated with a diagnostic (such as "first defined here").
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RelatedSpan {
    /// Human-readable label explaining why this location is related.
    pub label: String,
    /// The text concerned, as half-open UTF-8 byte offsets into the document.
    pub span: Range<usize>,
    /// The line of `span.start`, counted from 1.
    pub line: usize,
    /// The column of `span.start` in UTF-8 bytes from the start of its line, counted from 1.
    pub column: usize,
}

impl RelatedSpan {
    pub(crate) fn new(lines: &LineIndex, label: impl Into<String>, span: Range<usize>) -> Self {
        let (line, column) = lines.line_col(span.start);
        RelatedSpan { label: label.into(), span, line, column }
    }
}

/// One problem found in a document.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Diagnostic {
    /// What went wrong.
    pub code: Code,
    /// Whether the document is invalid because of it.
    pub severity: Severity,
    /// The text concerned, as half-open UTF-8 byte offsets into the document.
    pub span: Range<usize>,
    /// Optional narrower span inside `span` highlighting the offending identifier token (set on
    /// `duplicate-definition`, `endpoint-conflict`, and `containment-cycle` when named).
    pub focus_span: Option<Range<usize>>,
    /// The line of `span.start`, counted from 1.
    pub line: usize,
    /// The column of `span.start` in UTF-8 bytes from the start of its line, counted from 1.
    pub column: usize,
    /// Text for a person; not part of the contract.
    pub message: String,
    /// What the author can do about it, for a person; never empty and not part of the contract.
    pub help: String,
    /// Secondary source locations (such as `"first defined here"` or `"first written here"`).
    pub related: Vec<RelatedSpan>,
    /// How the dropped element was written, set on `duplicate-definition` and `endpoint-conflict`: the dropped
    /// element has no row and no provenance, so this is the only record of whether it was a node, an arrow, a
    /// bracket, or an annotation.
    pub dropped: Option<Spelling>,
}

/// Byte offset of the start of each line, for O(log L) line and column lookup.
pub(crate) struct LineIndex {
    starts: Vec<usize>,
    len: usize,
    /// Bytes of a leading byte order mark, which no column counts (ADR-003 2.1).
    bom: usize,
}

impl LineIndex {
    pub(crate) fn new(src: &str) -> Self {
        let mut starts = vec![0];
        for (i, &b) in src.as_bytes().iter().enumerate() {
            if b == b'\n' {
                starts.push(i + 1);
            }
        }
        LineIndex { starts, len: src.len(), bom: if src.starts_with('\u{feff}') { '\u{feff}'.len_utf8() } else { 0 } }
    }

    /// 1-based line and 1-based UTF-8 byte column of a byte offset. A leading byte order mark is not counted:
    /// the first character after it is column 1 of line 1.
    pub(crate) fn line_col(&self, offset: usize) -> (usize, usize) {
        let offset = offset.min(self.len);
        let idx = self.starts.partition_point(|&s| s <= offset) - 1;
        let start = if idx == 0 { self.bom } else { self.starts[idx] };
        (idx + 1, offset.saturating_sub(start) + 1)
    }
}

impl Diagnostic {
    pub(crate) fn new(lines: &LineIndex, code: Code, span: Range<usize>, message: impl Into<String>, help: impl Into<String>) -> Self {
        let (line, column) = lines.line_col(span.start);
        Diagnostic {
            code,
            severity: code.severity(),
            span,
            focus_span: None,
            line,
            column,
            message: message.into(),
            help: help.into(),
            related: Vec::new(),
            dropped: None,
        }
    }
}

impl fmt::Display for Diagnostic {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let sev = match self.severity {
            Severity::Error => "error",
            Severity::Warning => "warning",
        };
        write!(f, "{}:{}: {sev}[{}]: {}", self.line, self.column, self.code, self.message)
    }
}
