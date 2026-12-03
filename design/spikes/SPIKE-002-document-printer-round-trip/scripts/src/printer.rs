//! A throwaway document printer: writes a frame as gram text, with rows that have no identifier written inline
//! at their parent's member position (SPIKE-002).

use gram_frame::{classify, Frame, GraphClass, Handle, Row};
use gram_value::{Context, Value};

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Mode {
    /// Every row with members is a bracket pattern `[subject | members]`.
    Bracket,
    /// A two-node relationship is written as an arrow, and an anonymous path as a chain; everything else is a bracket.
    Arrow,
}

fn is_symbol(s: &str) -> bool {
    let mut chars = s.chars();
    chars.next().is_some_and(|c| c.is_ascii_alphabetic() || c == '_')
        && chars.all(|c| c.is_ascii_alphanumeric() || matches!(c, '_' | '.' | '-' | '@'))
}

pub fn name(s: &str) -> String {
    if is_symbol(s) {
        return s.to_string();
    }
    let mut out = String::from("`");
    for c in s.chars() {
        match c {
            '`' => out.push_str("\\`"),
            '\\' => out.push_str("\\\\"),
            '\n' => out.push_str("\\n"),
            '\t' => out.push_str("\\t"),
            '\r' => out.push_str("\\r"),
            '\u{8}' => out.push_str("\\b"),
            '\u{c}' => out.push_str("\\f"),
            c => out.push(c),
        }
    }
    out.push('`');
    out
}

pub fn record_text(row: &Row) -> Result<String, String> {
    Value::Map(row.props.clone()).to_text_in(Context::Record).map_err(|e| format!("a property has no gram text: {e:?}"))
}

fn subject(row: &Row) -> Result<String, String> {
    let mut s = String::new();
    if let Some(id) = &row.id {
        s.push_str(&name(id));
    }
    for l in &row.labels {
        s.push(':');
        s.push_str(&name(l));
    }
    if !row.props.is_empty() {
        if !s.is_empty() {
            s.push(' ');
        }
        s.push_str(&record_text(row)?);
    }
    Ok(s)
}

struct P<'a> {
    frame: &'a Frame,
    classes: Vec<GraphClass>,
    mode: Mode,
    emitted: Vec<bool>,
    parents: Vec<usize>,
}

fn has_content(r: &Row) -> bool {
    !r.labels.is_empty() || !r.props.is_empty() || !r.members.is_empty()
}

pub fn print(frame: &Frame, mode: Mode) -> Result<String, String> {
    let n = frame.rows().len();
    let mut parents = vec![0usize; n];
    for r in frame.rows() {
        for &m in &r.members {
            parents[m as usize] += 1;
        }
    }
    let mut p = P { frame, classes: classify(frame), mode, emitted: vec![false; n], parents: parents.clone() };
    p.emitted[0] = true;
    let mut out = String::new();
    let header = record_text(&frame.rows()[0])?;
    if !frame.rows()[0].props.is_empty() {
        out.push_str(&header);
        out.push('\n');
    }
    for i in 1..n {
        // An anonymous row that has a parent is written where the parent mentions it, whatever its handle.
        if !p.emitted[i] && !(frame.rows()[i].id.is_none() && parents[i] > 0) {
            let t = p.define(i as Handle)?;
            out.push_str(&t);
            out.push('\n');
        }
    }
    Ok(out)
}

impl P<'_> {
    fn row(&self, h: Handle) -> &Row {
        &self.frame.rows()[h as usize]
    }

    fn reference(&self, h: Handle) -> Result<String, String> {
        match &self.row(h).id {
            Some(id) => Ok(name(id)),
            None => Err(format!("anonymous row {h} is mentioned after it was written")),
        }
    }

    /// Write the definition of row `h` here, inline or as a statement.
    fn define(&mut self, h: Handle) -> Result<String, String> {
        self.emitted[h as usize] = true;
        let row = self.row(h).clone();
        if row.members.is_empty() {
            return Ok(format!("({})", subject(&row)?));
        }
        if self.mode == Mode::Arrow {
            match self.classes[h as usize] {
                GraphClass::Relationship => return self.arrow(h, &row),
                GraphClass::Path if row.id.is_none() && row.labels.is_empty() && row.props.is_empty() => {
                    if let Some(t) = self.chain(&row)? {
                        return Ok(t);
                    }
                }
                _ => {}
            }
        }
        let mut parts = Vec::new();
        for &m in &row.members {
            parts.push(self.bracket_member(m)?);
        }
        Ok(format!("[{} | {}]", subject(&row)?, parts.join(", ")))
    }

    /// Could the row be written where it is mentioned? An anonymous row must be; a named row can be when it has
    /// content to define it with.
    fn inlinable(&self, h: Handle) -> bool {
        !self.emitted[h as usize] && (self.row(h).id.is_none() || has_content(self.row(h)))
    }

    /// The lowest handle not yet written: the handle the next definition in the text will get.
    fn next_handle(&self) -> Handle {
        self.emitted.iter().position(|e| !e).map(|p| p as Handle).unwrap_or(u32::MAX)
    }

    /// Write the row here only when doing so gives it the handle it has. A named row whose handle is further
    /// off is mentioned by name and written later, in handle order.
    fn inline_now(&self, h: Handle) -> bool {
        self.inlinable(h) && (self.row(h).id.is_none() || h == self.next_handle())
    }

    fn bracket_member(&mut self, m: Handle) -> Result<String, String> {
        if self.emitted[m as usize] {
            self.reference(m)
        } else if self.inline_now(m) {
            self.define(m)
        } else {
            self.reference(m)
        }
    }

    fn endpoint(&mut self, m: Handle) -> Result<String, String> {
        if self.emitted[m as usize] {
            Ok(format!("({})", self.reference(m)?))
        } else if self.inline_now(m) {
            self.define(m)
        } else {
            Ok(format!("({})", self.reference(m)?))
        }
    }

    fn arrow_text(sub: &str, forward: bool) -> String {
        match (sub.is_empty(), forward) {
            (true, true) => "-->".into(),
            (true, false) => "<--".into(),
            (false, true) => format!("-[{sub}]->"),
            (false, false) => format!("<-[{sub}]-"),
        }
    }

    fn arrow(&mut self, _h: Handle, row: &Row) -> Result<String, String> {
        let (a, b) = (row.members[0], row.members[1]);
        let sub = subject(row)?;
        // Text order decides handle order, so write the endpoint with the lower handle first when both are written here.
        let reversed = self.inlinable(a) && self.inlinable(b) && b < a;
        if reversed {
            let left = self.endpoint(b)?;
            let right = self.endpoint(a)?;
            Ok(format!("{left}{}{right}", Self::arrow_text(&sub, false)))
        } else {
            let left = self.endpoint(a)?;
            let right = self.endpoint(b)?;
            Ok(format!("{left}{}{right}", Self::arrow_text(&sub, true)))
        }
    }

    /// An anonymous path as a chain `(n0)-[r1]->(n1)<-[r2]-(n2)`, when its relationships chain by shared endpoints.
    fn chain(&mut self, path: &Row) -> Result<Option<String>, String> {
        let rels: Vec<Handle> = path.members.clone();
        let k = rels.len();
        let ends: Vec<(Handle, Handle)> = rels
            .iter()
            .map(|&r| {
                let m = &self.row(r).members;
                if m.len() == 2 { Some((m[0], m[1])) } else { None }
            })
            .collect::<Option<_>>()
            .unwrap_or_default();
        if ends.len() != k {
            return Ok(None);
        }
        // Which node sits between two hops can be ambiguous when both hops share both endpoints, so try each choice and
        // keep one that writes every anonymous node once.
        let other = |e: (Handle, Handle), n: Handle| if e.0 == n { e.1 } else { e.0 };
        let common = |x: (Handle, Handle), y: (Handle, Handle)| {
            let mut c = Vec::new();
            for n in [x.0, x.1] {
                if (n == y.0 || n == y.1) && !c.contains(&n) {
                    c.push(n);
                }
            }
            c
        };
        let options: Vec<Vec<Handle>> = (0..k - 1).map(|j| common(ends[j], ends[j + 1])).collect();
        if options.iter().any(|o| o.is_empty()) {
            return Ok(None);
        }
        let total: usize = options.iter().map(|o| o.len()).product();
        let mut chosen: Option<(Vec<Handle>, Vec<bool>)> = None;
        let mut fallback: Option<(Vec<Handle>, Vec<bool>)> = None;
        'search: for pick in 0..total {
            let mut rest = pick;
            let mut nodes = vec![0 as Handle; k + 1];
            for j in 0..k - 1 {
                let o = &options[j];
                nodes[j + 1] = o[rest % o.len()];
                rest /= o.len();
            }
            nodes[0] = other(ends[0], nodes[1]);
            nodes[k] = other(ends[k - 1], nodes[k - 1]);
            let mut dirs = Vec::new();
            for j in 0..k {
                if ends[j] == (nodes[j], nodes[j + 1]) {
                    dirs.push(true);
                } else if ends[j] == (nodes[j + 1], nodes[j]) {
                    dirs.push(false);
                } else {
                    continue 'search;
                }
            }
            // An anonymous node can be written once, and not at all if it was written already.
            for (i, &n) in nodes.iter().enumerate() {
                if self.row(n).id.is_none() && (self.emitted[n as usize] || nodes[..i].contains(&n)) {
                    continue 'search;
                }
            }
            // Prefer a choice that gives every row the handle it has: simulate the order the text numbers rows in.
            let consistent = {
                let mut e = self.emitted.clone();
                let next = |e: &Vec<bool>| e.iter().position(|x| !x).unwrap_or(usize::MAX);
                let mut ok = true;
                for j in 0..=k {
                    if j < k {
                        let r = rels[j] as usize;
                        if !e[r] {
                            ok &= next(&e) == r;
                            e[r] = true;
                        }
                    }
                    let n = nodes[j] as usize;
                    if !e[n] {
                        let row = self.row(n as Handle);
                        if row.id.is_none() || (has_content(row) && n == next(&e)) {
                            ok &= next(&e) == n;
                            e[n] = true;
                        }
                    }
                }
                ok
            };
            if consistent {
                chosen = Some((nodes, dirs));
                break;
            }
            if fallback.is_none() {
                fallback = Some((nodes, dirs));
            }
        }
        // When no chain gives the rows their handles, a bracket is the better choice unless an anonymous node is shared
        // between hops, which only a chain can write.
        let shared_anonymous = ends.iter().flat_map(|e| [e.0, e.1]).any(|n| self.row(n).id.is_none() && self.parents[n as usize] > 1);
        let pick = if chosen.is_some() || shared_anonymous { chosen.or(fallback) } else { None };
        let Some((nodes, dirs)) = pick else { return Ok(None) };
        // Handles follow the text: each relationship is numbered before the node written where it starts, so
        // write the pieces in that order and assemble them left to right afterwards.
        let mut subs = Vec::new();
        let mut node_texts = Vec::new();
        for j in 0..k {
            let r = rels[j];
            let sub = if self.emitted[r as usize] {
                self.reference(r)?
            } else {
                self.emitted[r as usize] = true;
                subject(&self.row(r).clone())?
            };
            subs.push(sub);
            node_texts.push(self.endpoint(nodes[j])?);
        }
        node_texts.push(self.endpoint(nodes[k])?);
        let mut out = String::new();
        for j in 0..k {
            out.push_str(&node_texts[j]);
            out.push_str(&Self::arrow_text(&subs[j], dirs[j]));
        }
        out.push_str(&node_texts[k]);
        Ok(Some(out))
    }
}
