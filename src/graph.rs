//! Derived graph classification view over a [`Frame`].
//!
//! A [`Frame`] itself is graph-neutral: each row holds its `id`, `labels`, `props`, and ordered `members`.
//! This module projects an extended property-graph interpretation (`node`, `annotation`, `relationship`,
//! `path`, `sub-graph`, plus row 0 as `frame`) purely from a frame's member structure.

use crate::frame::{Frame, Handle};
use std::fmt;

/// The extended property-graph class derived for a row from its position and members.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum GraphClass {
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
    /// Row 0, the frame itself.
    Frame,
}

impl GraphClass {
    /// The class as written in the specification: `node`, `annotation`, `relationship`, `path`, `sub-graph`, `frame`.
    pub fn as_str(self) -> &'static str {
        match self {
            GraphClass::Node => "node",
            GraphClass::Annotation => "annotation",
            GraphClass::Relationship => "relationship",
            GraphClass::Path => "path",
            GraphClass::SubGraph => "sub-graph",
            GraphClass::Frame => "frame",
        }
    }
}

impl fmt::Display for GraphClass {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.as_str())
    }
}

/// A member as seen by [`derive_class`]: the member's key, its graph class, and, for a relationship, its two
/// endpoint keys.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Shape<K> {
    /// Identifies the member row.
    pub key: K,
    /// The member's graph class.
    pub class: GraphClass,
    /// The member's endpoints; read only when `class` is [`GraphClass::Relationship`].
    pub ends: [K; 2],
}

/// The graph class that a row's members determine (RFC-001 5.2).
///
/// | members | class |
/// |---|---|
/// | none | node |
/// | one | annotation |
/// | two nodes | relationship |
/// | two or more relationships, each sharing an endpoint with the one before | path |
/// | anything else | sub-graph |
pub fn derive_class<K: Copy + PartialEq>(members: &[Shape<K>]) -> GraphClass {
    match members.len() {
        0 => GraphClass::Node,
        1 => GraphClass::Annotation,
        2 if members.iter().all(|m| m.class == GraphClass::Node) => GraphClass::Relationship,
        _ => {
            let connected = members.iter().all(|m| m.class == GraphClass::Relationship)
                && members
                    .windows(2)
                    .all(|w| w[0].ends.iter().any(|e| w[1].ends.contains(e)));
            if connected {
                GraphClass::Path
            } else {
                GraphClass::SubGraph
            }
        }
    }
}

/// Derive the [`GraphClass`] of every row in `frame`, returning a `Vec` indexed by handle.
///
/// Row 0 is always [`GraphClass::Frame`]. Every other row is classified bottom-up from its members via
/// [`derive_class`].
pub fn classify(frame: &Frame) -> Vec<GraphClass> {
    let rows = frame.rows();
    let n = rows.len();
    if n == 0 {
        return Vec::new();
    }

    // Iterative post-order DFS so members are classified before containers.
    let mut colour = vec![0u8; n]; // 0 new, 1 on stack, 2 done
    let mut post = Vec::with_capacity(n);
    colour[0] = 2;
    for start in 1..n {
        if colour[start] != 0 {
            continue;
        }
        let mut stack = vec![(start, 0usize)];
        colour[start] = 1;
        while let Some(&mut (row, ref mut next)) = stack.last_mut() {
            if let Some(&m) = rows[row].members.get(*next) {
                *next += 1;
                let m = m as usize;
                if m < n && colour[m] == 0 {
                    colour[m] = 1;
                    stack.push((m, 0));
                }
            } else {
                colour[row] = 2;
                post.push(row);
                stack.pop();
            }
        }
    }

    let mut classes = vec![GraphClass::SubGraph; n];
    classes[0] = GraphClass::Frame;
    let mut ends: Vec<[Handle; 2]> = vec![[0, 0]; n];
    for row_idx in post {
        let row = &rows[row_idx];
        let mut shapes = Vec::with_capacity(row.members.len());
        let mut valid = true;
        for &m in &row.members {
            let mi = m as usize;
            if mi >= n {
                valid = false;
                break;
            }
            shapes.push(Shape { key: m, class: classes[mi], ends: ends[mi] });
        }
        if !valid {
            classes[row_idx] = GraphClass::SubGraph;
            continue;
        }
        let c = derive_class(&shapes);
        if c == GraphClass::Relationship {
            ends[row_idx] = [row.members[0], row.members[1]];
        }
        classes[row_idx] = c;
    }
    classes
}
