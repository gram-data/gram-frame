//! The semantic layer of the [gram](https://github.com/gram-data/tree-sitter-gram) notation.
//!
//! [`lower`] reads gram text with `tree-sitter-gram`, resolves identifiers and classifies every element, and
//! returns a [`Frame`] (a flat table with one [`Row`] per element) together with the [`Diagnostic`]s found on
//! the way. Property values are `gram-value` values. [`Lowering::provenance`] records how each row was written
//! (spans, arrow family and direction, label separators, value node kinds).
//!
//! The decisions behind the table layout, the lowering algorithm and the diagnostics are ADR-001, ADR-002 and
//! ADR-003 under `design/adr/`.
//!
//! ```
//! use gram_frame::{lower, Class};
//!
//! let out = lower("(a:Person)-[:KNOWS]->(b:Person)");
//! assert!(out.diagnostics.is_empty());
//! let classes: Vec<_> = out.frame.rows().iter().map(|r| r.class).collect();
//! assert_eq!(classes, [Class::Document, Class::Relationship, Class::Node, Class::Node]);
//! ```

#![forbid(unsafe_code)]
#![warn(missing_docs)]

mod diagnostic;
mod frame;
mod lower;
mod provenance;
mod value;

pub use diagnostic::{Code, Diagnostic, Severity};
pub use frame::{derive_class, Class, Frame, Handle, Row, Shape, Violation};
pub use lower::{lower, Lowering};
pub use provenance::{Arrow, ArrowFamily, Direction, LabelSep, PropProvenance, Provenance, RowProvenance, Spelling};
