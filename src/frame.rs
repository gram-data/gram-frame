//! The frame: a flat table with one row per element (ADR-001).

use gram_value::Map;
use std::collections::{HashMap, HashSet};
use std::fmt;

/// A row's handle: its 0-based position in the table.
pub type Handle = u32;

/// What kind of element a row is. Fixed when the row is created.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Class {
    /// No members.
    Node,
    /// Exactly one member.
    Annotation,
    /// Two members, both nodes.
    Relationship,
    /// Two or more members, all relationships, forming a connected walk.
    Path,
    /// Any other collection.
    SubGraph,
    /// The frame itself: row 0, the outermost pattern, which holds every other row. Its record is the header of the
    /// text the frame was made from. It is the only row of this class, it has no members, and its class is not derived.
    Frame,
}

impl Class {
    /// The class as written in the specification: `node`, `annotation`, `relationship`, `path`, `sub-graph`.
    pub fn as_str(self) -> &'static str {
        match self {
            Class::Node => "node",
            Class::Annotation => "annotation",
            Class::Relationship => "relationship",
            Class::Path => "path",
            Class::SubGraph => "sub-graph",
            Class::Frame => "frame",
        }
    }
}

impl fmt::Display for Class {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.as_str())
    }
}

/// One element of a document.
#[derive(Debug, Clone, PartialEq)]
pub struct Row {
    /// The identifier the author wrote, or `None` for an anonymous element.
    pub id: Option<String>,
    /// The element's class.
    pub class: Class,
    /// Labels in source order.
    pub labels: Vec<String>,
    /// The subject's record. Entries iterate in key order, as for every `gram-value` map; the order in which
    /// the author wrote them is kept in the provenance table.
    pub props: Map,
    /// Member rows in order. Empty for a node.
    pub members: Vec<Handle>,
}

/// A way a table can fail to be well-formed (ADR-001 2.4).
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Violation {
    /// Two rows have the same identifier.
    DuplicateId {
        /// The repeated identifier.
        id: String,
    },
    /// A member handle is not a row.
    MemberOutOfRange {
        /// The row holding the member.
        row: Handle,
        /// The handle that names no row.
        member: Handle,
    },
    /// A row is reachable from itself through its members.
    Cycle {
        /// A row on the cycle.
        row: Handle,
    },
    /// Row 0 is not the frame row, or the frame has no rows.
    MissingFrameRow,
    /// A row other than row 0 has the class `frame`.
    StrayFrameRow {
        /// The row.
        row: Handle,
    },
    /// The frame row has members. Its containment of every row is implicit.
    FrameRowHasMembers,
    /// A row's class differs from the class its members determine.
    ClassMismatch {
        /// The row.
        row: Handle,
        /// The class the row carries.
        stored: Class,
        /// The class its members determine.
        derived: Class,
    },
}

/// A flat table of elements. Row `n` is the row with handle `n`.
#[derive(Debug, Clone, Default)]
pub struct Frame {
    rows: Vec<Row>,
    by_id: HashMap<String, Handle>,
}

impl PartialEq for Frame {
    fn eq(&self, other: &Self) -> bool {
        self.rows == other.rows
    }
}

impl Frame {
    /// A frame holding `rows`, in handle order. Nothing is checked; see [`Frame::validate`].
    pub fn from_rows(rows: Vec<Row>) -> Self {
        let mut by_id = HashMap::with_capacity(rows.len());
        for (i, row) in rows.iter().enumerate() {
            if let Some(id) = &row.id {
                by_id.entry(id.clone()).or_insert(i as Handle);
            }
        }
        Frame { rows, by_id }
    }

    /// The rows, in handle order.
    pub fn rows(&self) -> &[Row] {
        &self.rows
    }

    /// The row with a handle.
    pub fn row(&self, handle: Handle) -> Option<&Row> {
        self.rows.get(handle as usize)
    }

    /// The handle of the row with an identifier.
    pub fn handle_of(&self, id: &str) -> Option<Handle> {
        self.by_id.get(id).copied()
    }

    /// Check the invariants of ADR-001 2.4 and return every violation; an empty list means well-formed.
    pub fn validate(&self) -> Vec<Violation> {
        let mut out = Vec::new();
        let n = self.rows.len();

        if self.rows.first().map(|r| r.class) != Some(Class::Frame) {
            out.push(Violation::MissingFrameRow);
        }
        for (i, row) in self.rows.iter().enumerate().skip(1) {
            if row.class == Class::Frame {
                out.push(Violation::StrayFrameRow { row: i as Handle });
            }
        }
        if self.rows.first().is_some_and(|r| r.class == Class::Frame && !r.members.is_empty()) {
            out.push(Violation::FrameRowHasMembers);
        }

        let mut seen = HashSet::new();
        for row in &self.rows {
            if let Some(id) = &row.id {
                if !seen.insert(id.as_str()) {
                    out.push(Violation::DuplicateId { id: id.clone() });
                }
            }
        }

        let mut in_range = true;
        for (i, row) in self.rows.iter().enumerate() {
            for &m in &row.members {
                if m as usize >= n {
                    in_range = false;
                    out.push(Violation::MemberOutOfRange { row: i as Handle, member: m });
                }
            }
        }
        if !in_range {
            return out;
        }

        // Cycles: iterative depth-first search with three colours.
        let mut colour = vec![0u8; n]; // 0 new, 1 on the stack, 2 done
        let mut cyclic = false;
        for start in 0..n {
            if colour[start] != 0 {
                continue;
            }
            let mut stack = vec![(start, 0usize)];
            colour[start] = 1;
            while let Some(&mut (row, ref mut next)) = stack.last_mut() {
                if let Some(&m) = self.rows[row].members.get(*next) {
                    *next += 1;
                    let m = m as usize;
                    match colour[m] {
                        0 => {
                            colour[m] = 1;
                            stack.push((m, 0));
                        }
                        1 => {
                            cyclic = true;
                            out.push(Violation::Cycle { row: m as Handle });
                        }
                        _ => {}
                    }
                } else {
                    colour[row] = 2;
                    stack.pop();
                }
            }
        }
        if cyclic {
            return out;
        }

        for (i, row) in self.rows.iter().enumerate() {
            if row.class == Class::Frame {
                continue;
            }
            let shapes: Vec<Shape<Handle>> = row
                .members
                .iter()
                .map(|&m| {
                    let member = &self.rows[m as usize];
                    let ends = match (member.class, member.members.as_slice()) {
                        (Class::Relationship, &[a, b]) => [a, b],
                        _ => [m, m],
                    };
                    Shape { key: m, class: member.class, ends }
                })
                .collect();
            let derived = derive_class(&shapes);
            if derived != row.class {
                out.push(Violation::ClassMismatch { row: i as Handle, stored: row.class, derived });
            }
        }
        out
    }
}

/// A member as seen by [`derive_class`]: the member's key, its class, and, for a relationship, its two
/// endpoint keys.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Shape<K> {
    /// Identifies the member row.
    pub key: K,
    /// The member's class.
    pub class: Class,
    /// The member's endpoints; read only when `class` is [`Class::Relationship`].
    pub ends: [K; 2],
}

/// The class that a row's members determine (ADR-002 2.3).
///
/// | members | class |
/// |---|---|
/// | none | node |
/// | one | annotation |
/// | two nodes | relationship |
/// | relationships, each sharing an endpoint with the one before | path |
/// | anything else | sub-graph |
pub fn derive_class<K: Copy + PartialEq>(members: &[Shape<K>]) -> Class {
    match members.len() {
        0 => Class::Node,
        1 => Class::Annotation,
        2 if members.iter().all(|m| m.class == Class::Node) => Class::Relationship,
        _ => {
            let connected = members.iter().all(|m| m.class == Class::Relationship)
                && members
                    .windows(2)
                    .all(|w| w[0].ends.iter().any(|e| w[1].ends.contains(e)));
            if connected {
                Class::Path
            } else {
                Class::SubGraph
            }
        }
    }
}
