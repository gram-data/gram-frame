//! The frame: a flat, graph-neutral table with one row per element (ADR-001).

use gram_value::Map;
use std::collections::{HashMap, HashSet};

/// A row's handle: its 0-based position in the table.
pub type Handle = u32;

/// One element of a document.
#[derive(Debug, Clone, PartialEq)]
pub struct Row {
    /// The identifier the author wrote, or `None` for an anonymous element.
    pub id: Option<String>,
    /// Labels in source order.
    pub labels: Vec<String>,
    /// The subject's record. Entries iterate in key order, as for every `gram-value` map; the order in which
    /// the author wrote them is kept in the provenance table.
    pub props: Map,
    /// Member rows in order. Empty for an atomic element and for row 0.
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
    /// The frame has no rows (row 0 is missing).
    MissingFrameRow,
    /// The frame row (row 0) has members. Its containment of every row is implicit.
    FrameRowHasMembers,
}

/// A flat table of elements. Row `n` is the row with handle `n`; row 0 is the frame itself.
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
    ///
    /// A row may be a member of several rows, anonymous or not, and that is not a violation: the anonymous node
    /// in the middle of `(:A)-[:R]->(:B)<-[:S]-(:C)` is listed by both relationships. Such a row can be written
    /// as text only once, as the shared node of a chain (ADR-001 2.4).
    pub fn validate(&self) -> Vec<Violation> {
        let mut out = Vec::new();
        let n = self.rows.len();

        if self.rows.is_empty() {
            out.push(Violation::MissingFrameRow);
            return out;
        }
        if !self.rows[0].members.is_empty() {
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
        out
    }
}
