//! Lowering of the `tree-sitter-gram` syntax tree to a frame (ADR-002).
//!
//! The work runs in steps over the whole document:
//!
//! 1. **Collect.** Walk the tree in source order, recording definitions (pending rows) and references.
//! 2. **Drop duplicates and invalid subjects.** In definition order, keep the first definition of an
//!    identifier and drop later ones, along with everything written inside them.
//! 3. **Resolve.** Resolve node references (creating implicit nodes), then bare-identifier members.
//! 4. **Cascade, find cycles, derive classes.** Drop rows that depend on dropped rows, drop rows on
//!    containment cycles, then derive classes members-first and report class conflicts.
//! 5. **Number.** Assign handles (ADR-001 2.2) and build the table.
//!
//! Before step 1, an explicit-stack walk of the syntax tree finds patterns nested deeper than
//! [`MAX_NESTING_DEPTH`] (ADR-010), so that no recursion in the steps below is deeper than the limit.

use crate::diagnostic::{Code, Diagnostic, LineIndex, RelatedSpan};
use crate::frame::{Frame, Row};
use crate::provenance::{
    Arrow, ArrowFamily, Direction, EntryProvenance, ItemProvenance, LabelSep, PropProvenance, Provenance, RowProvenance, Spelling,
};
use crate::value::{key_name, lower_value, name_text, named_children, text, ValueError};
use gram_value::{Map, Value};
use std::collections::{HashMap, HashSet};
use std::ops::Range;
use tree_sitter::{Node, Parser};

/// The deepest pattern nesting the frame accepts (ADR-010 2.1). A pattern directly in the document has depth 1; a
/// member of a bracket pattern, or the pattern an annotation applies to, is one level deeper than its container; the
/// hops and endpoints of a relationship chain share the chain's depth. A pattern deeper than this is reported with
/// `nesting-too-deep` and dropped with everything it contains.
pub const MAX_NESTING_DEPTH: usize = 256;

/// The result of lowering a document: the frame and every diagnostic, in diagnostic order.
///
/// A document with errors still yields the rows that survived. Such a frame is a subset of what the author
/// intended and is not authoritative while any diagnostic has [`Severity::Error`](crate::Severity::Error).
#[derive(Debug, Clone, PartialEq)]
pub struct Lowering {
    /// The element table.
    pub frame: Frame,
    /// Diagnostics ordered by span start, then by code.
    pub diagnostics: Vec<Diagnostic>,
    /// How each row was written. One record per row of `frame`.
    pub provenance: Provenance,
}

/// Lower gram text to a frame and diagnostics.
///
/// An element that contains a syntax error (an `ERROR` or `MISSING` node) is reported with `syntax-error` or
/// `missing-token` and produces no row.
pub fn lower(src: &str) -> Lowering {
    let mut parser = Parser::new();
    parser
        .set_language(&tree_sitter_gram::LANGUAGE.into())
        .expect("the bundled grammar loads");
    let tree = parser.parse(src, None).expect("parsing without a timeout always finishes");
    let root = tree.root_node();

    let mut doc = Doc {
        src,
        lines: None,
        defs: Vec::new(),
        node_refs: Vec::new(),
        bare_refs: Vec::new(),
        header_span: None,
        diags: Vec::new(),
        too_deep: HashSet::new(),
    };
    syntax_diagnostics(&mut doc, root);
    depth_diagnostics(&mut doc, root);
    doc.collect(root);
    let mut low = doc.finish();
    low.provenance.string_spans = multiline_strings(src, root);
    low.provenance.comment_spans = comments(src, root);
    low
}

/// The span of every string node whose text contains a line break, in source order.
fn multiline_strings(src: &str, root: Node<'_>) -> Vec<Range<usize>> {
    let mut out = Vec::new();
    let mut stack = vec![root];
    while let Some(n) = stack.pop() {
        if matches!(n.kind(), "string_literal" | "tagged_string") {
            if src[n.byte_range()].contains('\n') {
                out.push(n.byte_range());
            }
            continue;
        }
        let mut c = n.walk();
        let children: Vec<_> = n.children(&mut c).collect();
        stack.extend(children.into_iter().rev());
    }
    out
}

/// The span of every comment node, in source order. The whole tree is walked, so a comment is listed wherever the
/// parser put it: inside a tagged string, a dropped element or an error node. The `\r` of a CRLF line ending is
/// part of the grammar's line comment but not of the span.
fn comments(src: &str, root: Node<'_>) -> Vec<Range<usize>> {
    let mut out = Vec::new();
    let mut stack = vec![root];
    while let Some(n) = stack.pop() {
        if matches!(n.kind(), "comment" | "doc_comment") {
            let span = n.byte_range();
            out.push(span.start..span.start + src[span].trim_end_matches('\r').len());
            continue;
        }
        let mut c = n.walk();
        let children: Vec<_> = n.children(&mut c).collect();
        stack.extend(children.into_iter().rev());
    }
    out
}

// ---- pending elements -----------------------------------------------------------------------

#[derive(Clone, Copy)]
enum Member {
    /// A definition written (or created) in place.
    Def(usize),
    /// A node-form pattern with only an identifier: a reference to a row asserted to be a node.
    NodeRef(usize),
    /// A bare identifier inside `[v | ...]`: a reference to a row of any class.
    BareRef(usize),
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Target {
    Def(usize),
    Implicit(usize),
    None,
}

struct Ref {
    id: String,
    span: Range<usize>,
    id_span: Range<usize>,
    /// The definitions this reference is a member of. A reference is resolved while any of them survives.
    owners: Vec<usize>,
}

/// Start-offset tie-break: a path precedes its first relationship, which precedes its source node.
const RANK_PATH: u8 = 0;
const RANK_CONTAINER: u8 = 1;
const RANK_NODE: u8 = 2;

struct Def {
    id: Option<String>,
    labels: Vec<String>,
    /// `None` when the subject is invalid (repeated key, rejected value).
    props: Option<Map>,
    span: Range<usize>,
    rank: u8,
    /// The element this one is written inside, for dropping with a dropped duplicate.
    parent: Option<usize>,
    members: Vec<Member>,
    prov: DefProv,
    /// An identifier-only appearance: it restates an element that carries content elsewhere, and defines
    /// the element only when nothing else does.
    weak: bool,
}

/// The syntax facts of a definition, carried through to the provenance table.
struct DefProv {
    spelling: Spelling,
    id_span: Option<Range<usize>>,
    arrow: Option<Arrow>,
    label_seps: Vec<LabelSep>,
    label_sep_spans: Vec<Range<usize>>,
    label_spans: Vec<Range<usize>>,
    doc_comment: Option<Range<usize>>,
    props: Vec<RawProp>,
}

struct RawProp {
    key: String,
    key_span: Range<usize>,
    sep: LabelSep,
    sep_span: Range<usize>,
    value_span: Range<usize>,
    value_node_kind: String,
    tag_span: Option<Range<usize>>,
    array_items: Vec<ItemProvenance>,
    map_entries: Vec<EntryProvenance>,
}

struct Subject {
    id: Option<String>,
    labels: Vec<String>,
    /// `None` when the subject is invalid.
    props: Option<Map>,
    id_span: Option<Range<usize>>,
    label_seps: Vec<LabelSep>,
    label_sep_spans: Vec<Range<usize>>,
    label_spans: Vec<Range<usize>>,
    raw_props: Vec<RawProp>,
    /// A record was written, even an empty one.
    has_record: bool,
}

impl Subject {
    /// An identifier is the whole subject: no labels and no record. Such an appearance carries no content.
    fn is_bare_id(&self) -> bool {
        self.id.is_some() && self.labels.is_empty() && !self.has_record
    }

    /// A subject with no identifier, labels or properties.
    fn anonymous(props: Option<Map>) -> Self {
        Subject { id: None, labels: Vec::new(), props, id_span: None, label_seps: Vec::new(), label_sep_spans: Vec::new(), label_spans: Vec::new(), raw_props: Vec::new(), has_record: false }
    }
}

struct Item<'a> {
    key: String,
    key_span: Range<usize>,
    sep: LabelSep,
    sep_span: Range<usize>,
    value: Node<'a>,
    span: Range<usize>,
}

/// The doc comment written immediately before a syntax node, with nothing between.
fn doc_before(n: Node<'_>) -> Option<Range<usize>> {
    // A comment before the first member sits before the member list itself, not inside it.
    let prev = n.prev_sibling().or_else(|| {
        let parent = n.parent().filter(|p| p.kind() == "subject_pattern_elements")?;
        parent.prev_sibling()
    });
    prev.filter(|p| p.kind() == "doc_comment").map(|p| p.byte_range())
}

/// Family and direction of an arrow node.
fn arrow_of(src: &str, n: Node<'_>) -> Arrow {
    let direction = match n.kind() {
        "left_arrow" => Direction::Backward,
        "right_arrow" => Direction::Forward,
        "bidirectional_arrow" => Direction::Both,
        _ => Direction::Undirected,
    };
    let body = text(src, n).trim_start_matches('<').chars().next();
    let family = match body {
        Some('=') => ArrowFamily::Double,
        Some('~') => ArrowFamily::Squiggle,
        _ => ArrowFamily::Single,
    };
    let mut open = None;
    let mut close = None;
    let mut c = n.walk();
    for k in n.children(&mut c) {
        match k.kind() {
            "[" if open.is_none() => open = Some(k.start_byte()),
            "]" => close = Some(k.end_byte()),
            _ => {}
        }
    }
    let brackets = open.zip(close).map(|(s, e)| s..e);
    Arrow { family, direction, span: n.byte_range(), brackets }
}

/// The tag-name span and the scalar element provenance of a property value node.
fn value_parts(n: Node<'_>) -> (Option<Range<usize>>, Vec<ItemProvenance>) {
    match n.kind() {
        "tagged_string" => (n.child_by_field_name("tag").map(|t| t.byte_range()), Vec::new()),
        "array" => (
            None,
            named_children(n)
                .into_iter()
                .map(|e| ItemProvenance {
                    span: e.byte_range(),
                    node_kind: e.kind().to_string(),
                    tag_span: (e.kind() == "tagged_string").then(|| e.child_by_field_name("tag").map(|t| t.byte_range())).flatten(),
                })
                .collect(),
        ),
        _ => (None, Vec::new()),
    }
}

/// The provenance of each entry of a map value node (none for any other node).
fn map_entries(src: &str, n: Node<'_>) -> Vec<EntryProvenance> {
    if n.kind() != "map" {
        return Vec::new();
    }
    named_children(n)
        .into_iter()
        .filter(|e| e.kind() == "map_entry")
        .filter_map(|e| {
            let k = e.child_by_field_name("key")?;
            let v = e.child_by_field_name("value")?;
            let (tag_span, array_items) = value_parts(v);
            Some(EntryProvenance {
                key: key_name(src, k),
                key_span: k.byte_range(),
                value_span: v.byte_range(),
                value_node_kind: v.kind().to_string(),
                tag_span,
                array_items,
            })
        })
        .collect()
}

struct Doc<'s> {
    src: &'s str,
    lines: Option<LineIndex>,
    defs: Vec<Def>,
    node_refs: Vec<Ref>,
    bare_refs: Vec<Ref>,
    /// The span of the header record, when one was written.
    header_span: Option<Range<usize>>,
    diags: Vec<Diagnostic>,
    /// The syntax nodes of the outermost patterns beyond [`MAX_NESTING_DEPTH`]; collection does not enter them.
    too_deep: HashSet<usize>,
}

/// Find the outermost patterns nested deeper than [`MAX_NESTING_DEPTH`], report each, and remember them so that
/// collection treats each as an invalid subject: dropped without a row, and with every container that has it as a
/// member (ADR-010 2.1). The walk uses an explicit stack, and does not enter a pattern once it is beyond the limit.
fn depth_diagnostics(doc: &mut Doc<'_>, root: Node<'_>) {
    // (node, number of enclosing brackets and annotated patterns)
    let mut stack = vec![(root, 0usize)];
    while let Some((n, level)) = stack.pop() {
        let is_pattern = matches!(n.kind(), "node_pattern" | "subject_pattern" | "annotated_pattern" | "relationship_pattern");
        if is_pattern && level + 1 > MAX_NESTING_DEPTH {
            doc.too_deep.insert(n.id());
            doc.report(
                Code::NestingTooDeep,
                n.byte_range(),
                format!("pattern nested more than {MAX_NESTING_DEPTH} levels deep"),
                "Flatten the document: write a tree with relationships, a sequence as a literal list, or define inner elements at the top level and refer to them by identifier.",
            );
            continue;
        }
        let inner = level + usize::from(matches!(n.kind(), "subject_pattern" | "annotated_pattern"));
        let mut c = n.walk();
        let children: Vec<_> = n.children(&mut c).collect();
        stack.extend(children.into_iter().rev().map(|k| (k, inner)));
    }
}

/// How far before and after an error [`syntax_help`] looks for a backtick, in bytes.
const HELP_REACH: usize = 200;

/// The help for a `syntax-error`, naming the rules that are easy to break without noticing.
fn syntax_help(src: &str, span: &Range<usize>) -> &'static str {
    if src[span.start..].starts_with("/**/") {
        return "`/**/` is not a comment in gram. Write `//` for a comment, or `/** text */` for a doc comment.";
    }
    // Only a bounded stretch of text on each side is scanned, so that a long line with many errors stays linear.
    let mut from = span.start.saturating_sub(HELP_REACH);
    while !src.is_char_boundary(from) {
        from -= 1;
    }
    let mut to = src.len().min(span.end + HELP_REACH);
    while !src.is_char_boundary(to) {
        to += 1;
    }
    let start = src[from..span.start].rfind('\n').map_or(from, |i| from + i + 1);
    // The line the error ends on and the one after it, where a comment may have pushed the backtick.
    let end = src[span.end..to].match_indices('\n').nth(1).map_or(to, |(i, _)| span.end + i);
    if src[start..end].contains('`') {
        "A tag must touch its string (md`text`, or ```md), and an opening fence line takes no comment. Otherwise look for a missing or extra bracket, brace, comma or colon."
    } else {
        "Check this text and the lines just before it for a missing or extra bracket, parenthesis, brace, comma or colon."
    }
}

fn syntax_diagnostics(doc: &mut Doc<'_>, root: Node<'_>) {
    let mut stack = vec![root];
    while let Some(n) = stack.pop() {
        if n.is_error() {
            // The grammar has a newline token, so error recovery can begin an error node at the end of the line
            // before the offending text. Report it where the text starts.
            let mut span = n.byte_range();
            let text = &doc.src[span.clone()];
            if !text.trim_start().is_empty() {
                span.start += text.len() - text.trim_start().len();
            }
            let help = syntax_help(doc.src, &span);
            doc.report(Code::SyntaxError, span, "syntax error", help);
        } else if n.is_missing() {
            let span = n.byte_range();
            doc.report(
                Code::MissingToken,
                span,
                format!("missing {}", n.kind()),
                format!("Insert the missing {} here; an opening bracket or parenthesis earlier in the text is waiting for it.", n.kind()),
            );
        } else if n.has_error() {
            let mut c = n.walk();
            stack.extend(n.children(&mut c));
        }
    }
}

fn bad(n: Node<'_>) -> bool {
    n.has_error() || n.is_missing()
}

impl<'s> Doc<'s> {
    fn line_index(&mut self) -> &LineIndex {
        let src = self.src;
        self.lines.get_or_insert_with(|| LineIndex::new(src))
    }

    fn report(&mut self, code: Code, span: Range<usize>, message: impl Into<String>, help: impl Into<String>) {
        let d = Diagnostic::new(self.line_index(), code, span, message, help);
        self.diags.push(d);
    }

    /// Report with an optional focus span (the offending identifier token) and related locations.
    fn report_with(
        &mut self,
        code: Code,
        span: Range<usize>,
        focus: Option<Range<usize>>,
        related: Vec<(&str, Range<usize>)>,
        message: impl Into<String>,
        help: impl Into<String>,
    ) -> &mut Diagnostic {
        let lines = self.line_index();
        let mut d = Diagnostic::new(lines, code, span, message, help);
        d.focus_span = focus;
        d.related = related.into_iter().map(|(label, s)| RelatedSpan::new(lines, label, s)).collect();
        self.diags.push(d);
        self.diags.last_mut().expect("just pushed")
    }

    /// The line, from 1, that holds a byte offset.
    fn line_of(&mut self, offset: usize) -> usize {
        self.line_index().line_col(offset).0
    }

    // ---- step 1: collect --------------------------------------------------------------------

    fn collect(&mut self, root: Node<'_>) {
        // The frame row is the outermost pattern and its record is the header. It is always row 0, and it never has members.
        let header = root.child_by_field_name("root").filter(|r| !bad(*r));
        self.header_span = header.map(|r| r.byte_range());
        let (props, raw_props, _) = match header {
            Some(record) => {
                let items = self.record_items(record);
                self.props_lenient(items)
            }
            None => (Map::default(), Vec::new(), true),
        };
        let doc = Subject { raw_props, ..Subject::anonymous(Some(props)) };
        let d = self.new_def(doc, 0..self.src.len(), RANK_CONTAINER, None, Spelling::Frame);
        debug_assert_eq!(d, 0);
        // A doc comment immediately before the header record belongs to the frame row.
        self.defs[d].prov.doc_comment = header.and_then(doc_before);

        let mut c = root.walk();
        for child in root.named_children(&mut c) {
            if bad(child) {
                continue;
            }
            match child.kind() {
                "annotated_pattern" => {
                    self.annotated(child);
                }
                "subject_pattern" => {
                    self.bracket(child, None);
                }
                "node_pattern" => {
                    self.node(child, None, true);
                }
                "relationship_pattern" => {
                    self.chain(child, None);
                }
                // The header record, comments and error nodes produce no rows.
                _ => {}
            }
        }
    }

    /// A pattern beyond the nesting limit, standing in its container as an invalid subject: step 2 drops it
    /// without a diagnostic of its own (`nesting-too-deep` is reported by [`depth_diagnostics`]) and the cascade
    /// drops the containers that have it as a member.
    ///
    /// Each identifier the pattern defines (an identifier with labels, a record or members) gets a dropped definition
    /// of its own inside it, so that the identifier resolves to nothing afterwards, as for any other dropped element.
    fn too_deep_member(&mut self, n: Node<'_>, parent: usize) -> Member {
        let d = self.new_def(Subject::anonymous(None), n.byte_range(), RANK_CONTAINER, Some(parent), Spelling::Bracket);
        let mut stack = vec![n];
        while let Some(k) = stack.pop() {
            let mut c = k.walk();
            let children: Vec<_> = k.children(&mut c).collect();
            let has_elements = children.iter().any(|e| e.kind() == "subject_pattern_elements");
            if let Some(id) = k.child_by_field_name("identifier") {
                if k.child_by_field_name("labels").is_some() || k.child_by_field_name("record").is_some() || has_elements {
                    let s = Subject { id: Some(name_text(self.src, id)), ..Subject::anonymous(None) };
                    self.new_def(s, k.byte_range(), RANK_CONTAINER, Some(d), Spelling::Bracket);
                }
            }
            stack.extend(children);
        }
        Member::Def(d)
    }

    fn new_def(&mut self, s: Subject, span: Range<usize>, rank: u8, parent: Option<usize>, spelling: Spelling) -> usize {
        let prov = DefProv {
            spelling,
            id_span: s.id_span,
            arrow: None,
            label_seps: s.label_seps,
            label_sep_spans: s.label_sep_spans,
            label_spans: s.label_spans,
            doc_comment: None,
            props: s.raw_props,
        };
        self.defs.push(Def { id: s.id, labels: s.labels, props: s.props, span, rank, parent, members: Vec::new(), prov, weak: false });
        self.defs.len() - 1
    }

    fn subject<'a>(&mut self, n: Node<'a>, extra: Vec<Item<'a>>) -> Subject {
        let id_node = n.child_by_field_name("identifier");
        let id = id_node.map(|i| name_text(self.src, i));
        let mut labels = Vec::new();
        let mut label_seps = Vec::new();
        let mut label_sep_spans = Vec::new();
        let mut label_spans = Vec::new();
        if let Some(l) = n.child_by_field_name("labels") {
            let mut sep = LabelSep::Single;
            let mut sep_span = l.start_byte()..l.start_byte();
            let mut c = l.walk();
            for k in l.children(&mut c) {
                match k.kind() {
                    ":" => {
                        sep = LabelSep::Single;
                        sep_span = k.byte_range();
                    }
                    "::" => {
                        sep = LabelSep::Double;
                        sep_span = k.byte_range();
                    }
                    "symbol" | "quoted_name" => {
                        labels.push(name_text(self.src, k));
                        label_seps.push(sep);
                        label_sep_spans.push(sep_span.clone());
                        label_spans.push(k.byte_range());
                    }
                    _ => {}
                }
            }
        }
        let mut items = Vec::new();
        let record = n.child_by_field_name("record");
        if let Some(r) = record {
            items.extend(self.record_items(r));
        }
        items.extend(extra);
        let (props, raw_props) = self.props(items);
        Subject { id, labels, props, id_span: id_node.map(|i| i.byte_range()), label_seps, label_sep_spans, label_spans, raw_props, has_record: record.is_some() }
    }

    /// The entries of a record node.
    fn record_items<'a>(&self, record: Node<'a>) -> Vec<Item<'a>> {
        let mut items = Vec::new();
        let mut c = record.walk();
        for p in record.named_children(&mut c) {
            if p.kind() != "record_property" {
                continue;
            }
            if let (Some(k), Some(v)) = (p.child_by_field_name("key"), p.child_by_field_name("value")) {
                let mut sep = LabelSep::Single;
                let mut sep_span = k.end_byte()..k.end_byte();
                let mut pc = p.walk();
                for ch in p.children(&mut pc) {
                    match ch.kind() {
                        ":" => {
                            sep = LabelSep::Single;
                            sep_span = ch.byte_range();
                        }
                        "::" => {
                            sep = LabelSep::Double;
                            sep_span = ch.byte_range();
                        }
                        _ => {}
                    }
                }
                items.push(Item { key: key_name(self.src, k), key_span: k.byte_range(), sep, sep_span, value: v, span: p.byte_range() });
            }
        }
        items
    }

    /// Build a record, reporting repeated keys and rejected values. The record is `None` when the subject is
    /// invalid. The raw properties are the survivors' syntax facts, in source order.
    fn props(&mut self, items: Vec<Item<'_>>) -> (Option<Map>, Vec<RawProp>) {
        let (map, raw, valid) = self.props_lenient(items);
        (valid.then_some(map), raw)
    }

    /// Like `props`, but always returns the entries that were valid: the first of a repeated key, and every
    /// value that `gram-value` accepted. The flag says whether every entry was valid.
    fn props_lenient(&mut self, items: Vec<Item<'_>>) -> (Map, Vec<RawProp>, bool) {
        let mut seen: HashMap<String, Range<usize>> = HashMap::new();
        let mut entries: Vec<(String, Value)> = Vec::new();
        let mut raw = Vec::new();
        let mut valid = true;
        for item in items {
            if let Some(first) = seen.get(&item.key).cloned() {
                let help = format!("Remove the repeated {:?} or rename it; a key may appear once in a record.", item.key);
                self.report_with(
                    Code::DuplicateKey,
                    item.span,
                    Some(item.key_span),
                    vec![("first written here", first)],
                    format!("property key {:?} is repeated", item.key),
                    help,
                );
                valid = false;
                continue;
            }
            seen.insert(item.key.clone(), item.span.clone());
            let mut errs = Vec::new();
            match lower_value(self.src, item.value, &mut errs) {
                Some(v) => {
                    let (tag_span, array_items) = value_parts(item.value);
                    raw.push(RawProp {
                        key: item.key.clone(),
                        key_span: item.key_span,
                        sep: item.sep,
                        sep_span: item.sep_span,
                        value_span: item.value.byte_range(),
                        value_node_kind: item.value.kind().to_string(),
                        tag_span,
                        array_items,
                        map_entries: map_entries(self.src, item.value),
                    });
                    entries.push((item.key, v));
                }
                None => {
                    for e in errs {
                        match e {
                            ValueError::DuplicateKey { key, span, first_span } => {
                                let help = format!("Remove the repeated {key:?} or rename it; a key may appear once in a map.");
                                self.report_with(
                                    Code::DuplicateKey,
                                    span,
                                    None,
                                    vec![("first written here", first_span)],
                                    format!("map key {key:?} is repeated"),
                                    help,
                                );
                            }
                            ValueError::InvalidValue { span, message } => {
                                self.report(
                                    Code::InvalidValue,
                                    span,
                                    message,
                                    format!("Rewrite the value of {:?} as a number, a string, a boolean, a range, an array, a map, or a tagged string that gram accepts.", item.key),
                                );
                            }
                        }
                    }
                    valid = false;
                }
            }
        }
        match Value::map(entries) {
            Ok(Value::Map(m)) => (m, raw, valid),
            _ => (Map::default(), raw, false),
        }
    }

    /// A node-form pattern. With only an identifier it carries no content: nested, it is a reference; standalone, it
    /// is a weak definition that restates the element, or declares it when nothing else does. Anything else is a
    /// definition.
    fn node(&mut self, n: Node<'_>, parent: Option<usize>, standalone: bool) -> Member {
        let s = self.subject(n, Vec::new());
        let bare = s.is_bare_id();
        if !standalone && bare {
            let id_span = s.id_span.clone().unwrap_or_else(|| n.byte_range());
            self.node_refs.push(Ref { id: s.id.unwrap(), span: n.byte_range(), id_span, owners: parent.into_iter().collect() });
            return Member::NodeRef(self.node_refs.len() - 1);
        }
        let d = self.new_def(s, n.byte_range(), RANK_NODE, parent, Spelling::Node);
        self.defs[d].weak = bare;
        self.defs[d].prov.doc_comment = doc_before(n);
        Member::Def(d)
    }

    /// `[subject | members]`. A bracket with only an identifier and no members is the same bare appearance as a
    /// node-form `(id)`.
    fn bracket(&mut self, n: Node<'_>, parent: Option<usize>) -> Member {
        let s = self.subject(n, Vec::new());
        // The `elements` field is on both the `|` token and the list; take the list.
        let mut cursor = n.walk();
        let elements = n.named_children(&mut cursor).find(|e| e.kind() == "subject_pattern_elements");
        let bare = s.is_bare_id() && elements.is_none();
        if parent.is_some() && bare {
            let id_span = s.id_span.clone().unwrap_or_else(|| n.byte_range());
            self.node_refs.push(Ref { id: s.id.unwrap(), span: n.byte_range(), id_span, owners: parent.into_iter().collect() });
            return Member::NodeRef(self.node_refs.len() - 1);
        }
        let d = self.new_def(s, n.byte_range(), RANK_CONTAINER, parent, Spelling::Bracket);
        self.defs[d].weak = bare;
        self.defs[d].prov.doc_comment = doc_before(n);
        let Some(elements) = elements else {
            return Member::Def(d);
        };
        let mut c = elements.walk();
        for e in elements.named_children(&mut c) {
            if bad(e) {
                continue;
            }
            if self.too_deep.contains(&e.id()) {
                let m = self.too_deep_member(e, d);
                self.defs[d].members.push(m);
                continue;
            }
            let m = match e.kind() {
                "node_pattern" => self.node(e, Some(d), false),
                "subject_pattern" => self.bracket(e, Some(d)),
                "relationship_pattern" => self.chain(e, Some(d)),
                "pattern_reference" => {
                    let Some(id) = e.child_by_field_name("identifier") else { continue };
                    self.bare_refs.push(Ref { id: name_text(self.src, id), span: e.byte_range(), id_span: id.byte_range(), owners: vec![d] });
                    Member::BareRef(self.bare_refs.len() - 1)
                }
                _ => continue,
            };
            self.defs[d].members.push(m);
        }
        Member::Def(d)
    }

    /// `@k(v) @@id:Label pattern`: one anonymous or identified annotation of the pattern that follows.
    fn annotated(&mut self, n: Node<'_>) -> Option<usize> {
        let annotations = n.child_by_field_name("annotations")?;
        let target = n.child_by_field_name("elements")?;
        let mut extra = Vec::new();
        let mut identified = None;
        let mut c = annotations.walk();
        for a in annotations.named_children(&mut c) {
            match a.kind() {
                "identified_annotation" => {
                    debug_assert!(identified.is_none(), "grammar allows at most one identified_annotation");
                    identified = Some(a);
                }
                "property_annotation" => {
                    if let (Some(k), Some(v)) = (a.child_by_field_name("key"), a.child_by_field_name("value")) {
                        extra.push(Item {
                            key: text(self.src, k).to_string(),
                            key_span: k.byte_range(),
                            sep: LabelSep::Single,
                            sep_span: k.end_byte()..k.end_byte(),
                            value: v,
                            span: a.byte_range(),
                        });
                    }
                }
                _ => {}
            }
        }
        let s = match identified {
            Some(i) => self.subject(i, extra),
            None => {
                let (props, raw_props) = self.props(extra);
                Subject { raw_props, ..Subject::anonymous(props) }
            }
        };
        let d = self.new_def(s, n.byte_range(), RANK_CONTAINER, None, Spelling::AnnotationShorthand);
        self.defs[d].prov.doc_comment = doc_before(n);
        if self.too_deep.contains(&target.id()) {
            let m = self.too_deep_member(target, d);
            self.defs[d].members.push(m);
            return Some(d);
        }
        let m = match target.kind() {
            "node_pattern" => self.node(target, Some(d), false),
            "subject_pattern" => self.bracket(target, Some(d)),
            "relationship_pattern" => self.chain(target, Some(d)),
            _ => return Some(d),
        };
        self.defs[d].members.push(m);
        Some(d)
    }

    /// A chain of one or more hops. One hop is a relationship; more also produce a path row whose members are
    /// the relationships in walk order.
    fn chain(&mut self, n: Node<'_>, parent: Option<usize>) -> Member {
        // The grammar nests hops on the right: rel(left, kind, rel(left, kind, ... node)).
        let mut hops: Vec<(Node<'_>, Node<'_>, Node<'_>)> = Vec::new(); // (left node, arrow, hop node)
        let mut cur = n;
        let last = loop {
            let (Some(left), Some(kind), Some(right)) =
                (cur.child_by_field_name("left"), cur.child_by_field_name("kind"), cur.child_by_field_name("right"))
            else {
                return Member::Def(self.new_def(
                    Subject::anonymous(None),
                    n.byte_range(),
                    RANK_CONTAINER,
                    parent,
                    Spelling::Arrow,
                ));
            };
            hops.push((left, kind, cur));
            if right.kind() == "relationship_pattern" {
                cur = right;
            } else {
                break right;
            }
        };

        // Node j is the left node of hop j, and the right node of hop j-1.
        let node_elems: Vec<Node<'_>> = hops.iter().map(|h| h.0).chain(std::iter::once(last)).collect();

        let path = (hops.len() > 1).then(|| {
            let s = Subject::anonymous(Some(Map::default()));
            self.new_def(s, n.byte_range(), RANK_PATH, parent, Spelling::Path)
        });
        let hop_parent = path.or(parent);

        let mut hop_defs = Vec::new();
        for (i, &(left, kind, _)) in hops.iter().enumerate() {
            let s = self.subject(kind, Vec::new());
            let weak = s.is_bare_id();
            let span = left.start_byte()..node_elems[i + 1].end_byte();
            let d = self.new_def(s, span, RANK_CONTAINER, hop_parent, Spelling::Arrow);
            self.defs[d].weak = weak;
            self.defs[d].prov.arrow = Some(arrow_of(self.src, kind));
            hop_defs.push(d);
        }
        // A doc comment before the chain belongs to its first row.
        let head = path.unwrap_or(hop_defs[0]);
        self.defs[head].prov.doc_comment = doc_before(n);

        let mut node_members = Vec::new();
        for (j, &ne) in node_elems.iter().enumerate() {
            let owner = hop_defs[j.saturating_sub(1)];
            node_members.push(self.node(ne, Some(owner), false));
        }
        // A reference shared by two hops is owned by both; `self.node` above already added `hop_defs[j.saturating_sub(1)]`.
        for (j, m) in node_members.iter().enumerate() {
            if let Member::NodeRef(r) = *m {
                if j > 0 && j < hop_defs.len() {
                    self.node_refs[r].owners.push(hop_defs[j]);
                }
            }
        }

        for (i, &(_, kind, _)) in hops.iter().enumerate() {
            let (a, b) = (node_members[i], node_members[i + 1]);
            self.defs[hop_defs[i]].members = if kind.kind() == "left_arrow" { vec![b, a] } else { vec![a, b] };
        }
        match path {
            Some(p) => {
                self.defs[p].members = hop_defs.iter().map(|&h| Member::Def(h)).collect();
                Member::Def(p)
            }
            None => Member::Def(hop_defs[0]),
        }
    }

    // ---- steps 2 to 5 -----------------------------------------------------------------------

    fn finish(mut self) -> Lowering {
        let n = self.defs.len();

        // Definition order: by start offset, then rank, then creation order.
        let mut order: Vec<usize> = (0..n).collect();
        order.sort_by_key(|&d| (d != 0, self.defs[d].span.start, self.defs[d].rank, d));

        // Step 2: keep the first definition of each identifier; drop duplicates and invalid subjects.
        let mut alive = vec![true; n];
        let mut table: HashMap<String, usize> = HashMap::new();
        let mut invalid: HashSet<String> = HashSet::new();
        let mut weak_defs: Vec<usize> = Vec::new();
        for &d in &order {
            let id = self.defs[d].id.clone();
            if self.defs[d].parent.is_some_and(|p| !alive[p]) {
                alive[d] = false;
                invalid.extend(id);
                continue;
            }
            if let Some(id) = &id {
                // An identifier-only appearance carries no content. It is settled after every definition that
                // does, since it restates one of those or, failing that, declares the element itself.
                if self.defs[d].weak {
                    if invalid.contains(id) {
                        alive[d] = false;
                    } else {
                        weak_defs.push(d);
                    }
                    continue;
                }
                if table.contains_key(id) {
                    alive[d] = false;
                    let span = self.defs[d].span.clone();
                    let focus = self.defs[d].prov.id_span.clone();
                    let first_span = self.defs[table[id]].span.clone();
                    let first = self.line_of(first_span.start);
                    let help = format!("{id:?} was first defined on line {first}. To refer to it, write only the identifier; to define another element, use a different identifier.");
                    let dropped = self.defs[d].prov.spelling;
                    self.report_with(
                        Code::DuplicateDefinition,
                        span,
                        focus,
                        vec![("first defined here", first_span)],
                        format!("{id:?} is already defined"),
                        help,
                    )
                    .dropped = Some(dropped);
                    continue;
                }
                if invalid.contains(id) {
                    alive[d] = false;
                    continue;
                }
            }
            if self.defs[d].props.is_none() {
                alive[d] = false;
                invalid.extend(id);
                continue;
            }
            if let Some(id) = id {
                table.insert(id, d);
            }
        }

        // Settle identifier-only appearances. One that finds a definition restates it; with none, the first
        // becomes the definition and the rest restate it.
        let mut alias: Vec<Option<usize>> = vec![None; n];
        let mut arrow_restate: Vec<(usize, usize)> = Vec::new();
        for &d in &weak_defs {
            let id = self.defs[d].id.clone().expect("a weak appearance has an identifier");
            match table.get(&id) {
                None => {
                    table.insert(id, d);
                }
                Some(&orig) if self.defs[d].members.is_empty() => {
                    alive[d] = false;
                    alias[d] = Some(orig);
                }
                // An arrow restates a pattern, so its endpoints are compared once they are resolved.
                Some(&orig) => arrow_restate.push((d, orig)),
            }
        }

        // Step 3: resolve references. Node references first, so that bare members can resolve to the
        // implicit nodes they create.
        let mut implicit: Vec<String> = Vec::new();
        let mut implicit_at: Vec<(Range<usize>, Range<usize>)> = Vec::new();
        let mut implicit_ix: HashMap<String, usize> = HashMap::new();
        let mut node_target = vec![Target::None; self.node_refs.len()];
        let mut by_pos: Vec<usize> = (0..self.node_refs.len()).collect();
        by_pos.sort_by_key(|&r| self.node_refs[r].span.start);
        for r in by_pos {
            if !self.node_refs[r].owners.iter().any(|&o| alive[o]) {
                continue;
            }
            let id = self.node_refs[r].id.clone();
            if invalid.contains(&id) {
                continue;
            }
            node_target[r] = if let Some(&d) = table.get(&id) {
                Target::Def(d)
            } else if let Some(&j) = implicit_ix.get(&id) {
                Target::Implicit(j)
            } else {
                let span = self.node_refs[r].span.clone();
                let help = format!("If {id:?} should be a defined element, write it once with its labels or properties, such as ({id}:Label); if it names an existing element, check the spelling.");
                self.report(Code::UnresolvedReference, span, format!("{id:?} is not defined; an implicit node is created"), help);
                let id_span = self.node_refs[r].id_span.clone();
                implicit_at.push((self.node_refs[r].span.clone(), id_span));
                implicit.push(id.clone());
                implicit_ix.insert(id, implicit.len() - 1);
                Target::Implicit(implicit.len() - 1)
            };
        }
        let mut bare_target = vec![Target::None; self.bare_refs.len()];
        let mut by_pos: Vec<usize> = (0..self.bare_refs.len()).collect();
        by_pos.sort_by_key(|&r| self.bare_refs[r].span.start);
        for r in by_pos {
            if !self.bare_refs[r].owners.iter().any(|&o| alive[o]) {
                continue;
            }
            let id = self.bare_refs[r].id.clone();
            if invalid.contains(&id) {
                continue;
            }
            bare_target[r] = if let Some(&d) = table.get(&id) {
                Target::Def(d)
            } else if let Some(&j) = implicit_ix.get(&id) {
                Target::Implicit(j)
            } else {
                let span = self.bare_refs[r].span.clone();
                let help = format!("Define {id:?} elsewhere in the document, or check its spelling; a member written as a bare identifier must name an element that exists.");
                self.report(Code::UnresolvedMember, span, format!("{id:?} is not defined"), help);
                Target::None
            };
        }

        // Member targets per definition.
        let mut mt: Vec<Vec<Target>> = self
            .defs
            .iter()
            .map(|d| {
                d.members
                    .iter()
                    .map(|m| match *m {
                        Member::Def(i) => Target::Def(i),
                        Member::NodeRef(r) => node_target[r],
                        Member::BareRef(r) => bare_target[r],
                    })
                    .collect()
            })
            .collect();

        // A restating arrow must name the same endpoints as the relationship it restates. When it does, it is
        // that relationship; when it does not, it is dropped with `endpoint-conflict`.
        for &(d, orig) in &arrow_restate {
            alive[d] = false;
            let unresolved = |t: &Target| match *t {
                Target::None => true,
                Target::Def(i) => !alive[i] && alias[i].is_none() && i != d,
                Target::Implicit(_) => false,
            };
            if !alive[orig] || mt[d].iter().chain(&mt[orig]).any(unresolved) {
                alias[d] = Some(orig);
                continue;
            }
            if mt[d] == mt[orig] {
                alias[d] = Some(orig);
            } else {
                let span = self.defs[d].span.clone();
                let focus = self.defs[d].prov.id_span.clone();
                let id = self.defs[d].id.clone().unwrap_or_default();
                let first_span = self.defs[orig].span.clone();
                let first = self.line_of(first_span.start);
                let help = format!("{id:?} was first defined on line {first}. Repeat it with the same endpoints, or give this relationship a different identifier.");
                let dropped = self.defs[d].prov.spelling;
                self.report_with(
                    Code::EndpointConflict,
                    span,
                    focus,
                    vec![("first defined here", first_span)],
                    format!("{id:?} is already a relationship between other endpoints"),
                    help,
                )
                .dropped = Some(dropped);
            }
        }
        for row in mt.iter_mut() {
            for t in row.iter_mut() {
                if let Target::Def(i) = *t {
                    if let Some(orig) = alias[i] {
                        *t = Target::Def(orig);
                    }
                }
            }
        }

        // Step 4: cascade drops, then break containment cycles, until stable.
        let dependents = build_dependents(&mt);
        loop {
            cascade(&mt, &dependents, &mut alive);
            let (_post, cycles) = depth_first(&mt, &alive);
            if cycles.is_empty() {
                break;
            }
            // Report each cycle at the row on it that comes last in definition order, so the choice does not
            // depend on where a traversal entered the cycle.
            let mut pos = vec![0; n];
            for (i, &d) in order.iter().enumerate() {
                pos[d] = i;
            }
            for (_, members) in cycles {
                let closing = *members.iter().max_by_key(|&&m| pos[m]).expect("a cycle has rows");
                let span = self.defs[closing].span.clone();
                let focus = self.defs[closing].prov.id_span.clone();
                self.report_with(
                    Code::ContainmentCycle,
                    span,
                    focus,
                    Vec::new(),
                    "a row contains itself through its members",
                    "Remove a member from one of the elements on the cycle so that none contains itself, directly or through its members.",
                );
                for m in members {
                    alive[m] = false;
                }
            }
        }

        // Appearances of each identifier that resolved to a surviving row (the sources of `RowProvenance.mentions`).
        let mut def_mentions: Vec<Vec<Range<usize>>> = vec![Vec::new(); n];
        let mut implicit_mentions: Vec<Vec<Range<usize>>> = vec![Vec::new(); implicit.len()];
        for (d, def) in self.defs.iter().enumerate().skip(1) {
            if def.id.is_some() {
                let t = alias[d].unwrap_or(d);
                if alive[t] {
                    def_mentions[t].push(def.span.clone());
                }
            }
        }
        for (r, t) in node_target.iter().enumerate() {
            let span = self.node_refs[r].span.clone();
            match *t {
                Target::Def(i) => {
                    let t = alias[i].unwrap_or(i);
                    if alive[t] {
                        def_mentions[t].push(span);
                    }
                }
                Target::Implicit(j) => implicit_mentions[j].push(span),
                Target::None => {}
            }
        }
        for (r, t) in bare_target.iter().enumerate() {
            let span = self.bare_refs[r].span.clone();
            match *t {
                Target::Def(i) => {
                    let t = alias[i].unwrap_or(i);
                    if alive[t] {
                        def_mentions[t].push(span);
                    }
                }
                Target::Implicit(j) => implicit_mentions[j].push(span),
                Target::None => {}
            }
        }
        for m in def_mentions.iter_mut().chain(implicit_mentions.iter_mut()) {
            m.sort_by_key(|r| (r.start, r.end));
            m.dedup();
        }

        // Step 5: handles. Defined rows in definition order, then implicit rows in order of first reference.
        let mut handle = vec![u32::MAX; n];
        let mut next = 0u32;
        for &d in &order {
            if alive[d] {
                handle[d] = next;
                next += 1;
            }
        }
        let first_implicit = next;
        let target_handle = |t: Target| match t {
            Target::Def(i) => handle[i],
            Target::Implicit(j) => first_implicit + j as u32,
            Target::None => unreachable!("a surviving row has no unresolved member"),
        };
        let mut rows = Vec::new();
        let mut prov = Provenance::default();
        for &d in &order {
            if !alive[d] {
                continue;
            }
            let def = &mut self.defs[d];
            let row = rows.len() as u32;
            let p = std::mem::replace(
                &mut def.prov,
                DefProv {
                    spelling: Spelling::Node,
                    id_span: None,
                    arrow: None,
                    label_seps: Vec::new(),
                    label_sep_spans: Vec::new(),
                    label_spans: Vec::new(),
                    doc_comment: None,
                    props: Vec::new(),
                },
            );
            for rp in p.props {
                prov.props.push(PropProvenance {
                    row,
                    key: rp.key,
                    key_span: rp.key_span,
                    sep: rp.sep,
                    sep_span: rp.sep_span,
                    value_span: rp.value_span,
                    value_node_kind: rp.value_node_kind,
                    tag_span: rp.tag_span,
                    array_items: rp.array_items,
                    map_entries: rp.map_entries,
                });
            }
            prov.rows.push(RowProvenance {
                span: def.span.clone(),
                spelling: p.spelling,
                id_span: p.id_span,
                arrow: p.arrow,
                label_seps: p.label_seps,
                label_sep_spans: p.label_sep_spans,
                label_spans: p.label_spans,
                doc_comment: p.doc_comment,
                record_span: if d == 0 { self.header_span.clone() } else { None },
                mentions: std::mem::take(&mut def_mentions[d]),
            });
            rows.push(Row {
                id: def.id.take(),
                labels: std::mem::take(&mut def.labels),
                props: def.props.take().unwrap_or_default(),
                members: mt[d].iter().map(|&t| target_handle(t)).collect(),
            });
        }
        for (j, (id, (span, id_span))) in implicit.into_iter().zip(implicit_at).enumerate() {
            prov.rows.push(RowProvenance {
                span,
                spelling: Spelling::BareReference,
                id_span: Some(id_span),
                arrow: None,
                label_seps: Vec::new(),
                label_sep_spans: Vec::new(),
                label_spans: Vec::new(),
                doc_comment: None,
                record_span: None,
                mentions: std::mem::take(&mut implicit_mentions[j]),
            });
            rows.push(Row { id: Some(id), labels: Vec::new(), props: Map::default(), members: Vec::new() });
        }

        let mut diagnostics = self.diags;
        diagnostics.sort_by(|a, b| (a.span.start, a.code.as_str()).cmp(&(b.span.start, b.code.as_str())));
        Lowering { frame: Frame::from_rows(rows), diagnostics, provenance: prov }
    }
}

/// Reverse-dependency adjacency list: `dependents[m]` holds every row that has `Def(m)` as a member.
fn build_dependents(mt: &[Vec<Target>]) -> Vec<Vec<usize>> {
    let mut dependents = vec![Vec::new(); mt.len()];
    for (d, members) in mt.iter().enumerate() {
        for &t in members {
            if let Target::Def(m) = t {
                dependents[m].push(d);
            }
        }
    }
    dependents
}

/// Drop every row with a member that is dropped or unresolved, in O(N + E) time.
fn cascade(mt: &[Vec<Target>], dependents: &[Vec<usize>], alive: &mut [bool]) {
    let mut queue: Vec<usize> = Vec::new();
    for d in 0..mt.len() {
        if !alive[d] {
            queue.push(d);
        } else if mt[d].iter().any(|&t| matches!(t, Target::None)) {
            alive[d] = false;
            queue.push(d);
        }
    }
    while let Some(dead) = queue.pop() {
        for &owner in &dependents[dead] {
            if alive[owner] {
                alive[owner] = false;
                queue.push(owner);
            }
        }
    }
}

/// Depth-first search over surviving rows. Returns the post-order (members before containers) and, for each
/// cycle found, the row whose member closes it and the rows on the cycle.
fn depth_first(mt: &[Vec<Target>], alive: &[bool]) -> (Vec<usize>, Vec<(usize, Vec<usize>)>) {
    let n = mt.len();
    let mut colour = vec![0u8; n]; // 0 new, 1 on the stack, 2 done
    let mut post = Vec::new();
    let mut cycles = Vec::new();
    let mut seen: HashSet<Vec<usize>> = HashSet::new();
    for s in 0..n {
        if !alive[s] || colour[s] != 0 {
            continue;
        }
        let mut stack = vec![(s, 0usize)];
        colour[s] = 1;
        while let Some(&(d, i)) = stack.last() {
            if i < mt[d].len() {
                stack.last_mut().unwrap().1 += 1;
                if let Target::Def(m) = mt[d][i] {
                    if !alive[m] {
                        continue;
                    }
                    match colour[m] {
                        0 => {
                            colour[m] = 1;
                            stack.push((m, 0));
                        }
                        1 => {
                            let pos = stack.iter().position(|&(x, _)| x == m).unwrap();
                            let members: Vec<usize> = stack[pos..].iter().map(|&(x, _)| x).collect();
                            // A row listed twice as a member closes the same cycle twice; it is one cycle (ADR-002 2.3).
                            let mut key = members.clone();
                            key.sort_unstable();
                            if seen.insert(key) {
                                cycles.push((d, members));
                            }
                        }
                        _ => {}
                    }
                }
            } else {
                colour[d] = 2;
                post.push(d);
                stack.pop();
            }
        }
    }
    (post, cycles)
}
