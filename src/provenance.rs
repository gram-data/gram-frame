//! Provenance: syntax-level facts about each row (ADR-004).
//!
//! The frame holds what the document means. Provenance holds how it was written: where each element's text
//! is, which arrow family and direction a relationship used, whether a label followed `:` or `::`, and which
//! syntax-tree node each property value came from. A Layer 2 producer records it; a direct-to-frame parser does not.
//! The conformance corpus compares it for the cases that carry a `provenance.gram` (ADR-005 2.6).

use crate::frame::Handle;
use std::fmt;
use std::ops::Range;

/// How an element was written.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Spelling {
    /// A node pattern `(...)`.
    Node,
    /// An arrow-form relationship, one hop of a chain.
    Arrow,
    /// A bracket pattern `[... | ...]`.
    Bracket,
    /// The path row of a chain of two or more hops.
    Path,
    /// An annotation written with `@k(v)` or `@@id`.
    AnnotationShorthand,
    /// An implicit node created for a reference that no definition resolves.
    BareReference,
    /// The frame row, which spans the whole text and whose record is the header.
    Frame,
}

impl Spelling {
    /// The spelling as written in the specification.
    pub fn as_str(self) -> &'static str {
        match self {
            Spelling::Node => "node",
            Spelling::Arrow => "arrow",
            Spelling::Bracket => "bracket",
            Spelling::Path => "path",
            Spelling::AnnotationShorthand => "annotation-shorthand",
            Spelling::BareReference => "bare-reference",
            Spelling::Frame => "frame",
        }
    }
}

impl fmt::Display for Spelling {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.as_str())
    }
}

/// The body character of an arrow: `-`, `=` or `~`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum ArrowFamily {
    /// `-`, as in `-->`, `--` and `<-->`.
    Single,
    /// `=`, as in `==>`.
    Double,
    /// `~`, as in `~~>`.
    Squiggle,
}

/// Which way an arrow points.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Direction {
    /// `->`: from the left node to the right.
    Forward,
    /// `<-`: from the right node to the left.
    Backward,
    /// `<->`: both ways.
    Both,
    /// No head: `--`.
    Undirected,
}

/// The arrow of a relationship written in arrow form.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Arrow {
    /// The body character.
    pub family: ArrowFamily,
    /// The direction.
    pub direction: Direction,
    /// The byte span of the arrow token itself (distinct from `RowProvenance::span`, which covers the hop).
    pub span: Range<usize>,
    /// The byte span of `[...]` inside the arrow token, when present.
    pub brackets: Option<Range<usize>>,
}

/// The separator written before a label.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum LabelSep {
    /// `:`
    Single,
    /// `::`
    Double,
}

/// The syntax facts of one row.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RowProvenance {
    /// The element's text, as UTF-8 byte offsets. For an implicit row, the first reference to it. For a hop of a
    /// chain, from the hop's left node to its right node.
    pub span: Range<usize>,
    /// How the element was written.
    pub spelling: Spelling,
    /// The identifier's text, when the row has one.
    pub id_span: Option<Range<usize>>,
    /// The arrow, for a relationship written in arrow form.
    pub arrow: Option<Arrow>,
    /// The separator before each label, parallel to the row's `labels`.
    pub label_seps: Vec<LabelSep>,
    /// The byte span of each label separator (`:` or `::`), parallel to `label_seps`.
    pub label_sep_spans: Vec<Range<usize>>,
    /// The text of each label, parallel to the row's `labels`.
    pub label_spans: Vec<Range<usize>>,
    /// The doc comment (`/** ... */`) written immediately before the element, with nothing between.
    pub doc_comment: Option<Range<usize>>,
    /// For the frame row (row 0): the byte span of the header record (`{...}`) when the document wrote one, even an
    /// empty `{}`, and `None` when it did not. Always `None` on every other row.
    pub record_span: Option<Range<usize>>,
    /// The byte span of every appearance of the row's identifier that resolved to the row, in source order: its
    /// definition, a bare `(a)` that restated or declared it, a reference to it as a relationship endpoint or
    /// member, and the restating arrow of a relationship. A node appearance spans the node (`(a)`), a bare member
    /// spans the identifier, and any other element spans the element. Appearances dropped with a diagnostic are
    /// not listed. Empty for a row without an identifier and for the frame row.
    pub mentions: Vec<Range<usize>>,
}

/// The syntax facts of one scalar element inside a top-level array property value.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ItemProvenance {
    /// The byte span of the element.
    pub span: Range<usize>,
    /// The `tree-sitter-gram` node kind of the element (such as `integer`, `string_literal`, or `tagged_string`).
    pub node_kind: String,
    /// The byte span of the tag name, when the element is a tagged string. The tag touches the string that
    /// follows it.
    pub tag_span: Option<Range<usize>>,
}

/// The syntax facts of one entry of a map property value (`{k: v}` as the value of a property).
///
/// A map's values are scalars or arrays of scalars (maps do not nest in maps), so an entry has the same value
/// facts as a property whose value is a scalar or an array.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct EntryProvenance {
    /// The entry key.
    pub key: String,
    /// The text of the key.
    pub key_span: Range<usize>,
    /// The text of the value.
    pub value_span: Range<usize>,
    /// The `tree-sitter-gram` node kind of the value, such as `integer`, `string_literal` or `array`.
    pub value_node_kind: String,
    /// For `tagged_string` values, the byte span of the tag name.
    pub tag_span: Option<Range<usize>>,
    /// For `array` values, the byte span and node kind of each scalar element in source order.
    pub array_items: Vec<ItemProvenance>,
}

/// The syntax facts of one top-level property of a row.
///
/// The elements of an array value are recorded in `array_items` and the entries of a map value in `map_entries`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PropProvenance {
    /// The row the property belongs to.
    pub row: Handle,
    /// The property key.
    pub key: String,
    /// The text of the key.
    pub key_span: Range<usize>,
    /// The separator (`:` or `::`) between the key and value.
    pub sep: LabelSep,
    /// The byte span of the separator token (empty for `@k(v)` property annotations).
    pub sep_span: Range<usize>,
    /// The text of the value.
    pub value_span: Range<usize>,
    /// The `tree-sitter-gram` node kind the value was lowered from, such as `octal` or `string_literal`.
    pub value_node_kind: String,
    /// For `tagged_string` values, the byte span of the tag name.
    pub tag_span: Option<Range<usize>>,
    /// For `array` values, the byte span and node kind of each scalar element in source order.
    pub array_items: Vec<ItemProvenance>,
    /// For `map` values, each entry in source order (empty for non-maps).
    pub map_entries: Vec<EntryProvenance>,
}

/// Provenance of every row of a frame: one [`RowProvenance`] per row, indexed by handle, and the property
/// records in row order, each row's in the order the author wrote them.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct Provenance {
    pub(crate) rows: Vec<RowProvenance>,
    pub(crate) props: Vec<PropProvenance>,
    pub(crate) string_spans: Vec<Range<usize>>,
    pub(crate) comment_spans: Vec<Range<usize>>,
}

impl Provenance {
    /// The byte span of every string in the document that contains a line break, in source order. These are the
    /// fenced strings (``` ``` ```, with or without a tag), wherever they are written: in an element the frame
    /// keeps, in one it drops, or in text with a syntax error. A tool that inserts a line into the text must not
    /// start it inside one of these spans.
    pub fn string_spans(&self) -> &[Range<usize>] {
        &self.string_spans
    }

    /// The byte span of every comment in the document (`//` and `/** ... */`), in source order, wherever it is
    /// written, including in an element the frame drops. A span excludes the line ending. Which element a comment
    /// belongs to is the consumer's decision. In text with a syntax error these are the comments the parser
    /// recovers.
    pub fn comment_spans(&self) -> &[Range<usize>] {
        &self.comment_spans
    }

    /// The records of every row, in handle order.
    pub fn rows(&self) -> &[RowProvenance] {
        &self.rows
    }

    /// The record of the row with a handle.
    pub fn row(&self, handle: Handle) -> Option<&RowProvenance> {
        self.rows.get(handle as usize)
    }

    /// Every property record, ordered by row and then by source position.
    pub fn props(&self) -> &[PropProvenance] {
        &self.props
    }

    /// The property records of one row, in the order the author wrote them.
    pub fn props_of(&self, handle: Handle) -> &[PropProvenance] {
        let start = self.props.partition_point(|p| p.row < handle);
        let end = self.props.partition_point(|p| p.row <= handle);
        &self.props[start..end]
    }
}

/// ADR-013 4: the bindings must marshal every field of these types. `bindings/provenance-fields.json` lists each
/// field and the binding fields that carry it; the destructuring patterns below name every field (no `..`), so
/// adding one to a Rust type fails to compile here until it is listed, and the lists must match the manifest.
#[cfg(test)]
mod binding_fields {
    use super::*;
    use crate::diagnostic::{Diagnostic, RelatedSpan};

    macro_rules! fields {
        ($ty:ident { $($f:ident),* $(,)? }) => {{
            #[allow(dead_code)]
            fn exhaustive(v: &$ty) {
                let $ty { $($f: _),* } = v;
            }
            (stringify!($ty), vec![$(stringify!($f)),*])
        }};
    }

    #[test]
    fn the_binding_manifest_lists_every_field_of_the_rust_types() {
        let manifest: serde_json::Value =
            serde_json::from_str(include_str!("../bindings/provenance-fields.json")).unwrap();
        let types = [
            fields!(Provenance { rows, props, string_spans, comment_spans }),
            fields!(RowProvenance {
                span, spelling, id_span, arrow, label_seps, label_sep_spans, label_spans, doc_comment, record_span,
                mentions
            }),
            fields!(Arrow { family, direction, span, brackets }),
            fields!(ItemProvenance { span, node_kind, tag_span }),
            fields!(EntryProvenance { key, key_span, value_span, value_node_kind, tag_span, array_items }),
            fields!(PropProvenance {
                row, key, key_span, sep, sep_span, value_span, value_node_kind, tag_span, array_items, map_entries
            }),
            fields!(Diagnostic { code, severity, span, focus_span, line, column, message, help, related, dropped }),
            fields!(RelatedSpan { label, span, line, column }),
        ];
        for (name, mut rust) in types {
            let entry = manifest[name].as_object().unwrap_or_else(|| panic!("{name} is missing from the manifest"));
            let mut listed: Vec<&str> = entry.keys().map(String::as_str).collect();
            rust.sort_unstable();
            listed.sort_unstable();
            assert_eq!(rust, listed, "{name}: the manifest and the Rust type list different fields");
        }
        let known = ["Provenance", "RowProvenance", "Arrow", "ItemProvenance", "EntryProvenance", "PropProvenance", "Diagnostic", "RelatedSpan"];
        for key in manifest.as_object().unwrap().keys().filter(|k| !k.starts_with('_')) {
            assert!(known.contains(&key.as_str()), "the manifest lists {key}, which this test does not check");
        }
    }
}
