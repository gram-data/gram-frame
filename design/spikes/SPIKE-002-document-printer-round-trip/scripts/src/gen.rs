//! Random frames: built from structure, not from text, so shapes the corpus never wrote are reached.

use gram_frame::{Frame, Handle, Row};
use gram_value::{Map, Value};

pub struct Rng(pub u64);

impl Rng {
    pub fn next(&mut self) -> u64 {
        self.0 ^= self.0 << 13;
        self.0 ^= self.0 >> 7;
        self.0 ^= self.0 << 17;
        self.0
    }
    pub fn below(&mut self, n: usize) -> usize {
        (self.next() % n as u64) as usize
    }
    pub fn chance(&mut self, percent: usize) -> bool {
        self.below(100) < percent
    }
}

const WORDS: &[&str] = &["plain", "", "he said \"hi\"", "line\nbreak", "ünï", "true", "tab\there", "back\\slash", "with `tick`", "a b c"];
const LABELS: &[&str] = &["A", "B", "Person", "has space", "x-y", "ünï", "T1"];
const KEYS: &[&str] = &["k", "name", "n1", "with space", "ünï", "type"];

pub fn gen_value(rng: &mut Rng, depth: usize) -> Value {
    let v = match rng.below(if depth == 0 { 13 } else { 11 }) {
        0 => Some(Value::integer(rng.next() as i64 % 1000 - 500)),
        1 => Value::decimal([0.1, 1.5, -2.25, 1e300, -0.0, 5e-324, 123456.789][rng.below(7)]).ok(),
        2 => Some(Value::boolean(rng.chance(50))),
        3 | 4 => Some(Value::string(WORDS[rng.below(WORDS.len())])),
        5 => Value::tagged("md", WORDS[rng.below(WORDS.len())]).ok(),
        6 => Value::range(Some(Value::integer(rng.below(10) as i64)), Some(Value::integer(10 + rng.below(10) as i64))).ok(),
        7 => Value::measurement(Value::integer(rng.below(50) as i64), "m").ok(),
        8 => Value::big_integer("123456789012345678901234567890").ok(),
        9 => Value::big_decimal("1.00000000000000000000001").ok(),
        10 => {
            let n = 1 + rng.below(3);
            let kind = rng.below(3);
            Some(Value::array((0..n).map(|i| match kind {
                0 => Value::integer(i as i64 + rng.below(5) as i64),
                1 => Value::string(WORDS[rng.below(WORDS.len())]),
                _ => Value::boolean(rng.chance(50)),
            })))
        }
        _ => {
            let n = 1 + rng.below(3);
            let mut entries = Vec::new();
            for i in 0..n {
                let k = format!("{}{}", KEYS[rng.below(KEYS.len())], i);
                let inner = gen_value(rng, depth + 1);
                if inner.is_scalar() || matches!(inner, Value::Array(_)) {
                    entries.push((k, inner));
                }
            }
            Value::map(entries).ok()
        }
    };
    v.unwrap_or_else(|| Value::integer(0))
}

pub fn gen_props(rng: &mut Rng) -> Map {
    let n = if rng.chance(55) { 0 } else { 1 + rng.below(3) };
    let mut entries = Vec::new();
    for i in 0..n {
        entries.push((format!("{}{}", KEYS[rng.below(KEYS.len())], i), gen_value(rng, 0)));
    }
    match Value::map(entries) {
        Ok(Value::Map(m)) => m,
        _ => Map::default(),
    }
}

struct B {
    rows: Vec<Row>,
    named_nodes: Vec<Handle>,
    next: usize,
}

impl B {
    fn push(&mut self, row: Row) -> Handle {
        self.rows.push(row);
        (self.rows.len() - 1) as Handle
    }

    fn maybe_id(&mut self, rng: &mut Rng, percent: usize) -> Option<String> {
        if rng.chance(percent) {
            self.next += 1;
            Some(format!("e{}", self.next))
        } else {
            None
        }
    }

    fn labels(rng: &mut Rng) -> Vec<String> {
        (0..rng.below(3)).map(|_| LABELS[rng.below(LABELS.len())].to_string()).collect()
    }

    fn node(&mut self, rng: &mut Rng) -> Handle {
        let id = self.maybe_id(rng, 55);
        let (labels, props) = if rng.chance(25) { (vec![], Map::default()) } else { (Self::labels(rng), gen_props(rng)) };
        let h = self.push(Row { id: id.clone(), labels, props, members: vec![] });
        if id.is_some() {
            self.named_nodes.push(h);
        }
        h
    }

    fn node_or_ref(&mut self, rng: &mut Rng) -> Handle {
        if !self.named_nodes.is_empty() && rng.chance(35) {
            self.named_nodes[rng.below(self.named_nodes.len())]
        } else {
            self.node(rng)
        }
    }

    fn relationship(&mut self, rng: &mut Rng) -> Handle {
        let id = self.maybe_id(rng, 40);
        let r = self.push(Row { id, labels: Self::labels(rng), props: gen_props(rng), members: vec![] });
        let a = self.node_or_ref(rng);
        let b = self.node_or_ref(rng);
        self.rows[r as usize].members = if rng.chance(30) { vec![b, a] } else { vec![a, b] };
        r
    }

    fn path(&mut self, rng: &mut Rng) -> Handle {
        let k = 2 + rng.below(2);
        let named_path = rng.chance(20);
        let id = if named_path { self.maybe_id(rng, 100) } else { None };
        let (labels, props) = if named_path { (Self::labels(rng), gen_props(rng)) } else { (vec![], Map::default()) };
        let p = self.push(Row { id, labels, props, members: vec![] });
        // Order of a chain in text: r1, n0, r2, n1, ..., rk, n(k-1), nk.
        let mut rels = Vec::new();
        let mut nodes: Vec<Handle> = Vec::new();
        for j in 0..k {
            let id = self.maybe_id(rng, 40);
            let r = self.push(Row { id, labels: Self::labels(rng), props: gen_props(rng), members: vec![] });
            rels.push(r);
            let n = self.node_or_ref(rng);
            nodes.push(n);
            let _ = j;
        }
        let last = self.node_or_ref(rng);
        nodes.push(last);
        for j in 0..k {
            let (a, b) = (nodes[j], nodes[j + 1]);
            self.rows[rels[j] as usize].members = if rng.chance(35) { vec![b, a] } else { vec![a, b] };
        }
        self.rows[p as usize].members = rels;
        p
    }

    fn element(&mut self, rng: &mut Rng, depth: usize) -> Handle {
        match rng.below(if depth >= 2 { 4 } else { 7 }) {
            0 | 1 => self.node(rng),
            2 => self.relationship(rng),
            3 => self.path(rng),
            4 => {
                let id = self.maybe_id(rng, 60);
                let h = self.push(Row { id, labels: Self::labels(rng), props: gen_props(rng), members: vec![] });
                let m = self.element(rng, depth + 1);
                self.rows[h as usize].members = vec![m];
                h
            }
            _ => {
                let id = self.maybe_id(rng, 60);
                let h = self.push(Row { id, labels: Self::labels(rng), props: gen_props(rng), members: vec![] });
                let n = 1 + rng.below(4);
                let mut ms = Vec::new();
                for _ in 0..n {
                    let m = if rng.chance(25) && !self.named_nodes.is_empty() {
                        self.named_nodes[rng.below(self.named_nodes.len())]
                    } else {
                        self.element(rng, depth + 1)
                    };
                    if !ms.contains(&m) {
                        ms.push(m);
                    }
                }
                self.rows[h as usize].members = ms;
                h
            }
        }
    }
}

/// A frame that follows the handle order a document would give it.
pub fn gen_structured(rng: &mut Rng) -> Frame {
    let mut b = B { rows: vec![Row { id: None, labels: vec![], props: gen_props(rng), members: vec![] }], named_nodes: vec![], next: 0 };
    for _ in 0..1 + rng.below(6) {
        b.element(rng, 0);
    }
    Frame::from_rows(b.rows)
}

/// The same shapes with the rows shuffled, so the handle order is one no document produces.
pub fn gen_shuffled(rng: &mut Rng) -> Frame {
    let f = gen_structured(rng);
    let n = f.rows().len();
    let mut order: Vec<usize> = (1..n).collect();
    for i in (1..order.len()).rev() {
        order.swap(i, rng.below(i + 1));
    }
    // new position of old row h
    let mut at = vec![0 as Handle; n];
    for (new_pos, &old) in order.iter().enumerate() {
        at[old] = (new_pos + 1) as Handle;
    }
    let mut rows = vec![f.rows()[0].clone()];
    for &old in &order {
        let mut r = f.rows()[old].clone();
        r.members = r.members.iter().map(|&m| at[m as usize]).collect();
        rows.push(r);
    }
    Frame::from_rows(rows)
}

// ---- random documents -------------------------------------------------------------------------------------

use gram_value::Context;

struct T {
    next: usize,
    nodes: Vec<String>,
    any: Vec<String>,
}

fn record(rng: &mut Rng) -> String {
    let props = gen_props(rng);
    if props.is_empty() {
        return String::new();
    }
    Value::Map(props).to_text_in(Context::Record).unwrap_or_default()
}

impl T {
    fn fresh(&mut self) -> String {
        self.next += 1;
        format!("e{}", self.next)
    }

    fn labels(rng: &mut Rng) -> String {
        (0..rng.below(3)).map(|_| format!(":{}", crate::printer::name(LABELS[rng.below(LABELS.len())]))).collect()
    }

    fn node_def(&mut self, rng: &mut Rng) -> String {
        let mut labels = Self::labels(rng);
        let rec = record(rng);
        let id = if rng.chance(50) {
            let id = self.fresh();
            if labels.is_empty() && rec.is_empty() {
                labels = ":L".into();
            }
            self.nodes.push(id.clone());
            self.any.push(id.clone());
            id
        } else {
            String::new()
        };
        let sp = if rec.is_empty() { String::new() } else { format!(" {rec}") };
        format!("({id}{labels}{sp})")
    }

    fn node_or_ref(&mut self, rng: &mut Rng) -> String {
        if !self.nodes.is_empty() && rng.chance(35) {
            format!("({})", self.nodes[rng.below(self.nodes.len())])
        } else {
            self.node_def(rng)
        }
    }

    fn arrow(&mut self, rng: &mut Rng) -> String {
        let id = if rng.chance(40) {
            let id = self.fresh();
            self.any.push(id.clone());
            id
        } else {
            String::new()
        };
        let sp = format!("{id}{}", Self::labels(rng));
        let rec = record(rng);
        let inner = if rec.is_empty() { sp } else if sp.is_empty() { rec } else { format!("{sp} {rec}") };
        let (b, h) = [("-", ">"), ("=", ">"), ("~", ">")][rng.below(3)];
        match rng.below(4) {
            0 => format!("{b}[{inner}]{b}{h}"),
            1 => format!("<{b}[{inner}]{b}"),
            2 => format!("{b}[{inner}]{b}"),
            _ => format!("<{b}[{inner}]{b}{h}"),
        }
    }

    fn chain(&mut self, rng: &mut Rng) -> String {
        let hops = 1 + rng.below(3);
        let mut s = self.node_or_ref(rng);
        for _ in 0..hops {
            s.push_str(&self.arrow(rng));
            s.push_str(&self.node_or_ref(rng));
        }
        s
    }

    fn bracket(&mut self, rng: &mut Rng, depth: usize) -> String {
        let n = 1 + rng.below(3);
        let mut members = Vec::new();
        for _ in 0..n {
            members.push(match rng.below(if depth >= 2 { 3 } else { 5 }) {
                0 | 1 => self.node_or_ref(rng),
                2 if !self.any.is_empty() => self.any[rng.below(self.any.len())].clone(),
                2 => self.node_or_ref(rng),
                3 => self.chain(rng),
                _ => self.bracket(rng, depth + 1),
            });
        }
        let id = if rng.chance(50) {
            let id = self.fresh();
            self.any.push(id.clone());
            id
        } else {
            String::new()
        };
        let rec = record(rng);
        let sp = if rec.is_empty() { String::new() } else { format!(" {rec}") };
        format!("[{id}{}{sp} | {}]", Self::labels(rng), members.join(", "))
    }

    fn statement(&mut self, rng: &mut Rng) -> String {
        match rng.below(10) {
            0..=2 => self.node_def(rng),
            3..=5 => self.chain(rng),
            6 | 7 => self.bracket(rng, 0),
            8 => {
                let v = gen_value(rng, 1).to_text_in(Context::Value).unwrap_or_else(|_| "1".into());
                let target = if rng.chance(50) { self.node_or_ref(rng) } else { self.chain(rng) };
                format!("@{}({v}) {target}", KEYS[rng.below(3)].replace(' ', "_"))
            }
            _ => {
                // A weak definition: an identifier alone, written where nothing else defines it.
                let id = self.fresh();
                self.nodes.push(id.clone());
                self.any.push(id.clone());
                format!("({id})")
            }
        }
    }
}

/// A random document. It may have errors (a value the grammar rejects, a name the lowering refuses); callers skip those.
pub fn gen_document(rng: &mut Rng, reorder: bool) -> String {
    let mut t = T { next: 0, nodes: vec![], any: vec![] };
    let mut out = String::new();
    let rec = record(rng);
    if !rec.is_empty() {
        out.push_str(&rec);
        out.push('\n');
    }
    let mut statements: Vec<String> = (0..1 + rng.below(7)).map(|_| t.statement(rng)).collect();
    if reorder {
        // Moving statements makes references to elements that are defined further down.
        for i in (1..statements.len()).rev() {
            statements.swap(i, rng.below(i + 1));
        }
    }
    for s in statements {
        out.push_str(&s);
        out.push('\n');
    }
    out
}
