//! The semantic layer of the [gram](https://github.com/gram-data/tree-sitter-gram) notation.
//!
//! [`lower`] reads gram text with `tree-sitter-gram`, resolves identifiers and containment, and returns a
//! graph-neutral [`Frame`] (a flat table with one [`Row`] per element, row 0 holding the header record)
//! together with the [`Diagnostic`]s found on the way. Property values are `gram-value` values.
//! [`Lowering::provenance`] records how each row was written (spans, arrow family and direction, label
//! separators, value node kinds), and [`graph::classify`] derives extended property-graph classes
//! (`node`, `annotation`, `relationship`, `path`, `sub-graph`, `frame`) on demand.
//!
//! The decisions behind the table layout, the lowering algorithm and the diagnostics are ADR-001, ADR-002 and
//! ADR-003 under `design/adr/`.
//!
//! ```
//! use gram_frame::{lower, graph::{classify, GraphClass}};
//!
//! let out = lower("(a:Person)-[:KNOWS]->(b:Person)");
//! assert!(out.diagnostics.is_empty());
//! assert_eq!(classify(&out.frame), [GraphClass::Frame, GraphClass::Relationship, GraphClass::Node, GraphClass::Node]);
//! ```

#![forbid(unsafe_code)]
#![warn(missing_docs)]

mod diagnostic;
mod frame;
pub mod graph;
mod lower;
pub mod profile;
mod provenance;
mod value;

pub use diagnostic::{Code, Diagnostic, RelatedSpan, Severity};
pub use frame::{Frame, Handle, Row, Violation};
pub use graph::{classify, derive_class, GraphClass, Shape};
pub use lower::{lower, Lowering, MAX_NESTING_DEPTH};
pub use profile::{Profile, ProfileContext, ProfileDiagnostic, PropertyGraph};
pub use provenance::{Arrow, ArrowFamily, Direction, EntryProvenance, ItemProvenance, LabelSep, PropProvenance, Provenance, RowProvenance, Spelling};
