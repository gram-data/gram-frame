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

use crate::diagnostic::{Code, Diagnostic};
use crate::frame::{derive_class, Class, Frame, Row, Shape};
use crate::value::{key_name, lower_value, name_text, text};
use gram_value::{Map, Value};
use std::collections::{HashMap, HashSet};
use std::ops::Range;
use tree_sitter::{Node, Parser};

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

    let mut doc = Doc { src, defs: Vec::new(), node_refs: Vec::new(), bare_refs: Vec::new(), diags: Vec::new() };
    syntax_diagnostics(&mut doc, root);
    doc.collect(root);
    doc.finish()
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
}

struct Subject {
    id: Option<String>,
    labels: Vec<String>,
    props: Option<Map>,
}

struct Item<'a> {
    key: String,
    value: Node<'a>,
    span: Range<usize>,
}

struct Doc<'s> {
    src: &'s str,
    defs: Vec<Def>,
    node_refs: Vec<Ref>,
    bare_refs: Vec<Ref>,
    diags: Vec<Diagnostic>,
}

fn syntax_diagnostics(doc: &mut Doc<'_>, root: Node<'_>) {
    let mut stack = vec![root];
    while let Some(n) = stack.pop() {
        if n.is_error() {
            let span = n.byte_range();
            doc.report(Code::SyntaxError, span, "syntax error");
        } else if n.is_missing() {
            let span = n.byte_range();
            doc.report(Code::MissingToken, span, format!("missing {}", n.kind()));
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
    fn report(&mut self, code: Code, span: Range<usize>, message: impl Into<String>) {
        let d = Diagnostic::new(self.src, code, span, message);
        self.diags.push(d);
    }

    // ---- step 1: collect --------------------------------------------------------------------

    fn collect(&mut self, root: Node<'_>) {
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

    fn new_def(&mut self, s: Subject, span: Range<usize>, rank: u8, parent: Option<usize>) -> usize {
        self.defs.push(Def { id: s.id, labels: s.labels, props: s.props, span, rank, parent, members: Vec::new() });
        self.defs.len() - 1
    }

    fn subject<'a>(&mut self, n: Node<'a>, extra: Vec<Item<'a>>) -> Subject {
        let id = n.child_by_field_name("identifier").map(|i| name_text(self.src, i));
        let mut labels = Vec::new();
        if let Some(l) = n.child_by_field_name("labels") {
            let mut c = l.walk();
            for k in l.named_children(&mut c) {
                if matches!(k.kind(), "symbol" | "quoted_name") {
                    labels.push(name_text(self.src, k));
                }
            }
        }
        let mut items = Vec::new();
        if let Some(r) = n.child_by_field_name("record") {
            let mut c = r.walk();
            for p in r.named_children(&mut c) {
                if p.kind() != "record_property" {
                    continue;
                }
                if let (Some(k), Some(v)) = (p.child_by_field_name("key"), p.child_by_field_name("value")) {
                    items.push(Item { key: key_name(self.src, k), value: v, span: p.byte_range() });
                }
            }
        }
        items.extend(extra);
        let props = self.props(items);
        Subject { id, labels, props }
    }

    /// Build a record, reporting repeated keys and rejected values. `None` when the subject is invalid.
    fn props(&mut self, items: Vec<Item<'_>>) -> Option<Map> {
        let mut seen = HashSet::new();
        let mut entries: Vec<(String, Value)> = Vec::new();
        let mut valid = true;
        for item in items {
            if !seen.insert(item.key.clone()) {
                self.report(Code::DuplicateKey, item.span, format!("property key {:?} is repeated", item.key));
                valid = false;
                continue;
            }
            match lower_value(self.src, item.value) {
                Ok(v) => entries.push((item.key, v)),
                Err(msg) => {
                    self.report(Code::InvalidValue, item.value.byte_range(), msg);
                    valid = false;
                }
            }
        }
        if !valid {
            return None;
        }
        match Value::map(entries) {
            Ok(Value::Map(m)) => Some(m),
            _ => None,
        }
    }

    /// A node-form pattern: a reference when it has only an identifier and is not standalone, else a definition.
    fn node(&mut self, n: Node<'_>, parent: Option<usize>, standalone: bool) -> Member {
        let s = self.subject(n, Vec::new());
        let only_id = s.id.is_some() && s.labels.is_empty() && s.props.as_ref().is_some_and(|p| p.is_empty());
        if !standalone && only_id {
            self.node_refs.push(Ref { id: s.id.unwrap(), span: n.byte_range(), owners: parent.into_iter().collect() });
            return Member::NodeRef(self.node_refs.len() - 1);
        }
        Member::Def(self.new_def(s, n.byte_range(), RANK_NODE, parent))
    }

    /// `[subject | members]`.
    fn bracket(&mut self, n: Node<'_>, parent: Option<usize>) -> usize {
        let s = self.subject(n, Vec::new());
        let d = self.new_def(s, n.byte_range(), RANK_CONTAINER, parent);
        // The `elements` field is on both the `|` token and the list; take the list.
        let mut cursor = n.walk();
        let elements = n.named_children(&mut cursor).find(|e| e.kind() == "subject_pattern_elements");
        let Some(elements) = elements else {
            return d;
        };
        let mut c = elements.walk();
        for e in elements.named_children(&mut c) {
            if bad(e) {
                continue;
            }
            let m = match e.kind() {
                "node_pattern" => self.node(e, Some(d), false),
                "subject_pattern" => Member::Def(self.bracket(e, Some(d))),
                "relationship_pattern" => self.chain(e, Some(d)),
                "pattern_reference" => {
                    let Some(id) = e.child_by_field_name("identifier") else { continue };
                    self.bare_refs.push(Ref { id: name_text(self.src, id), span: e.byte_range(), owners: vec![d] });
                    Member::BareRef(self.bare_refs.len() - 1)
                }
                _ => continue,
            };
            self.defs[d].members.push(m);
        }
        d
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
                "identified_annotation" => identified = Some(a),
                "property_annotation" => {
                    if let (Some(k), Some(v)) = (a.child_by_field_name("key"), a.child_by_field_name("value")) {
                        extra.push(Item { key: text(self.src, k).to_string(), value: v, span: a.byte_range() });
                    }
                }
                _ => {}
            }
        }
        let s = match identified {
            Some(i) => self.subject(i, extra),
            None => {
                let props = self.props(extra);
                Subject { id: None, labels: Vec::new(), props }
            }
        };
        let d = self.new_def(s, n.byte_range(), RANK_CONTAINER, None);
        let m = match target.kind() {
            "node_pattern" => self.node(target, Some(d), false),
            "subject_pattern" => Member::Def(self.bracket(target, Some(d))),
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
                    Subject { id: None, labels: Vec::new(), props: None },
                    n.byte_range(),
                    RANK_CONTAINER,
                    parent,
                ));
            };
            hops.push((left, kind, cur));
            if right.kind() == "relationship_pattern" {
                cur = right;
            } else {
                break right;
            }
        };

        let path = (hops.len() > 1).then(|| {
            let s = Subject { id: None, labels: Vec::new(), props: Some(Map::default()) };
            self.new_def(s, n.byte_range(), RANK_PATH, parent)
        });
        let hop_parent = path.or(parent);

        let mut hop_defs = Vec::new();
        for &(_, kind, hop) in &hops {
            let s = self.subject(kind, Vec::new());
            hop_defs.push(self.new_def(s, hop.byte_range(), RANK_CONTAINER, hop_parent));
        }

        // Node j is the left node of hop j, and the right node of hop j-1.
        let node_elems: Vec<Node<'_>> = hops.iter().map(|h| h.0).chain(std::iter::once(last)).collect();
        let mut node_members = Vec::new();
        for (j, &ne) in node_elems.iter().enumerate() {
            let owner = hop_defs[j.saturating_sub(1)];
            node_members.push(self.node(ne, Some(owner), false));
        }
        // A reference shared by two hops is owned by both.
        for (j, m) in node_members.iter().enumerate() {
            if let Member::NodeRef(r) = *m {
                if j < hop_defs.len() {
                    self.node_refs[r].owners.push(hop_defs[j]);
                }
                if j > 0 {
                    self.node_refs[r].owners.push(hop_defs[j - 1]);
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
        order.sort_by_key(|&d| (self.defs[d].span.start, self.defs[d].rank, d));

        // Step 2: keep the first definition of each identifier; drop duplicates and invalid subjects.
        let mut alive = vec![true; n];
        let mut table: HashMap<String, usize> = HashMap::new();
        let mut invalid: HashSet<String> = HashSet::new();
        for &d in &order {
            let id = self.defs[d].id.clone();
            if self.defs[d].parent.is_some_and(|p| !alive[p]) {
                alive[d] = false;
                invalid.extend(id);
                continue;
            }
            if let Some(id) = &id {
                if table.contains_key(id) {
                    alive[d] = false;
                    let span = self.defs[d].span.clone();
                    self.report(Code::DuplicateDefinition, span, format!("{id:?} is already defined"));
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

        // Step 3: resolve references. Node references first, so that bare members can resolve to the
        // implicit nodes they create.
        let mut implicit: Vec<String> = Vec::new();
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
                self.report(Code::UnresolvedReference, span, format!("{id:?} is not defined; an implicit node is created"));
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
                self.report(Code::UnresolvedMember, span, format!("{id:?} is not defined"));
                Target::None
            };
        }

        // Member targets per definition.
        let mt: Vec<Vec<Target>> = self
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

        // Step 4a/4b: cascade drops, then break containment cycles, until stable.
        let post = loop {
            cascade(&mt, &mut alive);
            let (post, cycles) = depth_first(&mt, &alive);
            if cycles.is_empty() {
                break post;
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
                self.report(Code::ContainmentCycle, span, "a row contains itself through its members");
                for m in members {
                    alive[m] = false;
                }
            }
        };

        // Step 4c: classes, members first.
        // Keys: a definition index, or `n + j` for implicit node `j`.
        let mut class: Vec<Option<Class>> = vec![None; n];
        let mut ends: Vec<[usize; 2]> = vec![[0, 0]; n];
        for &d in &post {
            if !alive[d] {
                continue;
            }
            let mut shapes: Vec<Shape<usize>> = Vec::new();
            let mut dead = false;
            for (mi, &t) in mt[d].iter().enumerate() {
                let (k, cls, e) = match t {
                    Target::None => {
                        dead = true;
                        break;
                    }
                    Target::Def(i) if !alive[i] => {
                        dead = true;
                        break;
                    }
                    Target::Def(i) => (i, class[i].expect("members are classified first"), ends[i]),
                    Target::Implicit(j) => (n + j, Class::Node, [n + j, n + j]),
                };
                if let Member::NodeRef(r) = self.defs[d].members[mi] {
                    if cls != Class::Node {
                        let span = self.node_refs[r].span.clone();
                        let id = self.node_refs[r].id.clone();
                        self.report(Code::ClassConflict, span, format!("{id:?} is a {cls}, not a node"));
                        dead = true;
                        continue;
                    }
                }
                shapes.push(Shape { key: k, class: cls, ends: e });
            }
            if dead {
                alive[d] = false;
                continue;
            }
            let c = derive_class(&shapes);
            if c == Class::Relationship {
                ends[d] = [shapes[0].key, shapes[1].key];
            }
            class[d] = Some(c);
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
        for &d in &order {
            if !alive[d] {
                continue;
            }
            let def = &mut self.defs[d];
            rows.push(Row {
                id: def.id.take(),
                class: class[d].expect("a surviving row has a class"),
                labels: std::mem::take(&mut def.labels),
                props: def.props.take().unwrap_or_default(),
                members: mt[d].iter().map(|&t| target_handle(t)).collect(),
            });
        }
        for id in implicit {
            rows.push(Row { id: Some(id), class: Class::Node, labels: Vec::new(), props: Map::default(), members: Vec::new() });
        }

        let mut diagnostics = self.diags;
        diagnostics.sort_by(|a, b| (a.span.start, a.code.as_str()).cmp(&(b.span.start, b.code.as_str())));
        Lowering { frame: Frame::from_rows(rows), diagnostics }
    }
}

/// Drop every row with a member that is dropped or unresolved, until nothing changes.
fn cascade(mt: &[Vec<Target>], alive: &mut [bool]) {
    loop {
        let mut changed = false;
        for d in 0..mt.len() {
            if alive[d]
                && mt[d].iter().any(|&t| match t {
                    Target::None => true,
                    Target::Def(i) => !alive[i],
                    Target::Implicit(_) => false,
                })
            {
                alive[d] = false;
                changed = true;
            }
        }
        if !changed {
            return;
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
                            cycles.push((d, stack[pos..].iter().map(|&(x, _)| x).collect()));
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
