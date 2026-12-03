//! Comparing frames up to renumbering without a general isomorphism search.
//!
//! A named row is identified by its identifier. An anonymous row is identified by where it sits: it is reached from
//! a named row or from a parentless anonymous row, and an anonymous row with several parents (the shared node of a
//! chain) is numbered by first visit, so the sharing is part of the form. The frame is written out from its roots in
//! a fixed order (named rows by identifier, then parentless anonymous rows by their structure) and two frames are
//! equivalent when the texts are equal.

use gram_frame::{Frame, Handle};
use std::collections::HashMap;

struct W<'a> {
    frame: &'a Frame,
    seen: HashMap<Handle, usize>,
}

impl W<'_> {
    fn body(&mut self, h: Handle) -> String {
        let row = &self.frame.rows()[h as usize];
        let mut ms = Vec::new();
        for &m in &row.members {
            let mr = &self.frame.rows()[m as usize];
            ms.push(match &mr.id {
                Some(id) => format!("#{id}"),
                None => match self.seen.get(&m) {
                    Some(k) => format!("^{k}"),
                    None => {
                        let k = self.seen.len();
                        self.seen.insert(m, k);
                        format!("({})", self.body(m))
                    }
                },
            });
        }
        format!("{:?}|{:?}|{:?}|[{}]", row.id, row.labels, row.props, ms.join(","))
    }
}

pub fn canonical(frame: &Frame) -> String {
    let n = frame.rows().len();
    let mut parents = vec![0usize; n];
    for r in frame.rows() {
        for &m in &r.members {
            parents[m as usize] += 1;
        }
    }
    let local = |h: usize| {
        let mut w = W { frame, seen: HashMap::new() };
        w.body(h as Handle)
    };
    let mut named: Vec<(String, usize)> = (1..n).filter_map(|h| frame.rows()[h].id.clone().map(|id| (id, h))).collect();
    named.sort();
    let mut anon_roots: Vec<(String, usize)> = (1..n).filter(|&h| frame.rows()[h].id.is_none() && parents[h] == 0).map(|h| (local(h), h)).collect();
    anon_roots.sort();
    let mut w = W { frame, seen: HashMap::new() };
    let mut out = w.body(0);
    for (_, h) in named {
        out.push('\n');
        out.push_str(&w.body(h as Handle));
    }
    for (_, h) in anon_roots {
        out.push('\n');
        let k = w.seen.len();
        w.seen.insert(h as Handle, k);
        out.push_str(&format!("({})", w.body(h as Handle)));
    }
    out
}

pub fn equivalent(a: &Frame, b: &Frame) -> bool {
    canonical(a) == canonical(b)
}
