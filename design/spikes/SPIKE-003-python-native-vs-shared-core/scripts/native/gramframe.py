"""SPIKE-003 native port: the frame lowered in Python from ADR-001..003 and the tree-sitter-gram node types.

``lower(text) -> (rows, diags)`` with the shapes ``scripts/runner.py`` describes.
"""
import re
from dataclasses import dataclass, field
import tree_sitter_gram
from tree_sitter import Language, Parser
import gram_value as gv

_PARSER = Parser(Language(tree_sitter_gram.language()))

# ---------------------------------------------------------------- values (section 1)

_ESC = {"b": "\b", "f": "\f", "n": "\n", "r": "\r", "t": "\t", "/": "/", "\\": "\\"}


def unescape(s, quote):
    out, i = [], 0
    while i < len(s):
        c = s[i]
        if c != "\\" or i + 1 >= len(s):
            out.append(c)
            i += 1
            continue
        n = s[i + 1]
        if n in _ESC:
            out.append(_ESC[n])
        elif n == quote:
            out.append(n)
        else:
            out.append("\\" + n)
        i += 2
    return "".join(out)


def text(n):
    return n.text.decode("utf-8")


def content(n):
    c = n.child_by_field_name("content")
    return text(c) if c is not None else ""


def string_of(n):
    full = text(n)
    return content(n) if full.startswith("```") else unescape(content(n), full[0])


class ValueError_(Exception):
    def __init__(self, node, message, code="invalid-value"):
        self.node, self.message, self.code = node, message, code


def check(res, node):
    if not res.ok:
        raise ValueError_(node, "; ".join(str(d) for d in res.diagnostics))
    return res.value


def number(n):
    k, t = n.type, text(n)
    if k == "integer":
        if t == "-0":      # spec/values.md 2.1: `-0` lowers to the integer 0; gram_value's constructor rejects it
            return gv.integer(0)
        return check(gv.integer_from_digits(t), n)
    if k == "decimal":
        return check(gv.decimal_from_text(t), n)
    if k in ("hexadecimal", "octal"):
        # spec/values.md 2.1: `0x[0-9a-fA-F]+` and `0[0-7]+` (so `010` is 8); neither has a sign
        return gv.integer(int(t[2:], 16) if k == "hexadecimal" else int(t, 8))
    if k == "measurement":
        m = re.fullmatch(r"(.*?)([A-Za-z]+)", t)
        mag = m.group(1)
        magv = check(gv.integer_from_digits(mag) if re.fullmatch(r"-?\d+", mag) else gv.decimal_from_text(mag), n)
        return check(gv.measurement(magv, m.group(2)), n)
    raise ValueError_(n, f"unexpected numeric node {k}")


def lower_value(n, errs):
    k = n.type
    if k in ("integer", "decimal", "hexadecimal", "octal", "measurement"):
        return number(n)
    if k == "boolean_literal":
        return gv.boolean(text(n) == "true")
    if k == "symbol":
        return check(gv.string(text(n)), n)
    if k == "string_literal":
        return check(gv.string(string_of(n)), n)
    if k == "tagged_string":
        tag = text(n.child_by_field_name("tag"))
        rest = text(n)[len(tag):]
        body = content(n) if rest.startswith("```") else unescape(content(n), rest[0])
        return check(gv.tagged(tag, body), n)
    if k == "range":
        lo, hi = n.child_by_field_name("lower"), n.child_by_field_name("upper")
        return check(gv.range_(number(lo) if lo is not None else None, number(hi) if hi is not None else None), n)
    if k == "array":
        return gv.array(lower_value(c, errs) for c in n.named_children if c.type != "comment")
    if k == "map":
        return lower_entries([c for c in n.named_children if c.type == "map_entry"], errs)
    raise ValueError_(n, f"unexpected value node {k}")


def key_of(n):
    k = n.type
    if k == "symbol":
        return text(n)
    if k == "quoted_name":
        return unescape(content(n), "`")
    return unescape(content(n), '"')


def lower_entries(entries, errs):
    """Map entries: a repeated key keeps the first value and is reported; scanning goes on."""
    seen = {}
    for e in entries:
        key = key_of(e.child_by_field_name("key"))
        if key in seen:
            errs.append(("duplicate-key", e.start_byte, e.end_byte, f"Remove or rename the repeated key `{key}`."))
            continue
        try:
            seen[key] = lower_value(e.child_by_field_name("value"), errs)
        except ValueError_ as ex:
            errs.append((ex.code, ex.node.start_byte, ex.node.end_byte, f"Change the value of `{key}`: {ex.message}"))
    return gv.MapValue(tuple(sorted(seen.items(), key=lambda kv: kv[0].encode("utf-8"))))


def lower_props(pairs, errs):
    """pairs: (key, key_node, value_node, entry_node). Returns a dict of entries, or None when anything was rejected."""
    entries, before = {}, len(errs)
    for key, vnode, enode in pairs:
        if key in entries:
            errs.append(("duplicate-key", enode.start_byte, enode.end_byte, f"Remove or rename the repeated key `{key}`."))
            continue
        try:
            entries[key] = lower_value(vnode, errs)
        except ValueError_ as ex:
            errs.append((ex.code, ex.node.start_byte, ex.node.end_byte, f"Change the value of `{key}`: {ex.message}"))
    return None if len(errs) > before else entries


def as_map(entries):
    return gv.MapValue(tuple(sorted(entries.items(), key=lambda kv: kv[0].encode("utf-8"))))


# ---------------------------------------------------------------- model (sections 2 and 3)

RANK = {"path": 0, "arrow": 1}
ARROWS = ("right_arrow", "left_arrow", "bidirectional_arrow", "undirected_arrow")


@dataclass(eq=False)
class Item:
    kind: str                    # node, bracket, arrow, path, annotation, implicit
    id: object
    labels: list
    props: dict
    start: int
    end: int
    members: list = field(default_factory=list)   # Item | Ref
    weak: bool = False
    dropped: bool = False
    stands_for: object = None
    parent: object = None
    arrow_kind: str = ""


@dataclass(eq=False)
class Ref:
    id: str
    start: int
    end: int
    member: bool            # True: bare identifier member of [v | ...]; False: node reference
    owners: list = field(default_factory=list)
    resolved: object = None
    reported: bool = False


def identifier(n):
    f = n.child_by_field_name("identifier")
    if f is None:
        return None
    if f.type == "quoted_name":
        return unescape(content(f), "`")
    return text(f)


def labels_of(n):
    l = n.child_by_field_name("labels")
    return [text(c) if c.type == "symbol" else unescape(content(c), "`") for c in l.named_children] if l is not None else []


def pairs_of(rec_children):
    return [(key_of(e.child_by_field_name("key")), e.child_by_field_name("value"), e) for e in rec_children]


class Lowerer:
    def __init__(self):
        self.diags = []
        self.items = []          # defined items (strong, then promoted weak), in collection order
        self.weaks = []
        self.ids = {}
        self.invalid = set()
        self.refs = []           # in source order
        self.header = {}
        self.implicit = {}       # id -> Item, created while a reference to it is alive

    def diag(self, code, sev, a, b, help_):
        self.diags.append((code, sev, a, b, help_))

    def record_errors(self, errs):
        for code, a, b, h in errs:
            self.diag(code, "error", a, b, h)

    # ---- step 1: collect
    def discard(self, n, report=True):
        """Everything defined inside a dropped element goes with it: its identifiers resolve to nothing.
        Property errors inside it are still reported, as for any written record."""
        if n is None:
            return
        k = n.type
        if k in ("node_pattern", "subject_pattern") or k in ARROWS:
            ident = identifier(n)
            if ident is not None and (labels_of(n) or n.child_by_field_name("record") is not None
                                      or any(c.type == "subject_pattern_elements" for c in n.named_children)):
                self.invalid.add(ident)
        if k == "identified_annotation" and identifier(n) is not None:
            self.invalid.add(identifier(n))
        if k == "record" and not report:
            return
        if k == "record":
            errs = []
            lower_props(pairs_of([c for c in n.named_children if c.type == "record_property"]), errs)
            self.record_errors(errs)
            return
        if k == "property_annotation" and not report:
            return
        if k == "property_annotation":
            errs = []
            lower_props([(text(n.child_by_field_name("key")), n.child_by_field_name("value"), n)], errs)
            self.record_errors(errs)
            return
        for c in n.named_children:
            self.discard(c, report)

    def register(self, item, span):
        """Enter a strong definition. Returns False when it is dropped (a duplicate, or an invalid identifier)."""
        if item.id is not None and item.id in self.ids:
            self.diag("duplicate-definition", "error", span[0], span[1],
                      f"`{item.id}` is already defined; remove this definition or give it another identifier.")
            item.dropped = True
            return False
        if item.id is not None and item.id in self.invalid:
            item.dropped = True
            return False
        if item.id is not None:
            self.ids[item.id] = item
        self.items.append(item)
        return True

    def props_of(self, n):
        rec = n.child_by_field_name("record")
        if rec is None:
            return {}
        errs = []
        entries = lower_props(pairs_of([c for c in rec.named_children if c.type == "record_property"]), errs)
        self.record_errors(errs)
        return entries

    def element(self, n, owner):
        """Collect one nested or top-level pattern. Returns an Item, a Ref, or None when dropped."""
        k = n.type
        if n.has_error:   # a pattern with a syntax error produces no row; the error is reported once, from the tree
            self.discard(n, report=False)
            return None
        if k == "node_pattern":
            return self.subject(n, "node", owner, None)
        if k == "subject_pattern":
            els = next((c for c in n.named_children if c.type == "subject_pattern_elements"), None)
            return self.subject(n, "bracket", owner, els)
        if k == "relationship_pattern":
            return self.chain(n, owner)
        if k == "annotated_pattern":
            return self.annotated(n, owner)
        return None

    def subject(self, n, kind, owner, elements):
        ident, labels = identifier(n), labels_of(n)
        has_record = n.child_by_field_name("record") is not None
        bare = ident is not None and not labels and not has_record and elements is None
        if bare and owner is not None:
            ref = Ref(ident, n.start_byte, n.end_byte, False, [owner])
            self.refs.append(ref)
            return ref
        item = Item(kind, ident, labels, None, n.start_byte, n.end_byte, weak=bare, parent=owner)
        if bare:
            item.props = {}
            self.weaks.append(item)
            return item
        item.props = self.props_of(n)
        if item.props is None:
            item.dropped = True
            if ident is not None and ident in self.ids:
                self.diag("duplicate-definition", "error", n.start_byte, n.end_byte,
                          f"`{ident}` is already defined; remove this definition or give it another identifier.")
            elif ident is not None:
                self.invalid.add(ident)
            self.discard_elements(elements)
            return None
        if not self.register(item, (n.start_byte, n.end_byte)):
            self.discard_elements(elements)
            return None
        if elements is not None:
            for c in elements.named_children:
                if c.type == "comment":
                    continue
                if c.type == "pattern_reference":
                    r = Ref(identifier(c), c.start_byte, c.end_byte, True, [item])
                    self.refs.append(r)
                    item.members.append(r)
                else:
                    item.members.append(self.element(c, item))
        return item

    def discard_elements(self, elements):
        if elements is not None:
            self.discard(elements)

    def chain(self, n, owner):
        """A relationship pattern of one or more hops. Returns the path item, or the single relationship item."""
        hops, cur = [], n
        while cur.type == "relationship_pattern":
            hops.append(cur)
            cur = cur.child_by_field_name("right")
        nodes = [h.child_by_field_name("left") for h in hops] + [cur]
        path = None
        if len(hops) > 1:
            path = Item("path", None, [], {}, n.start_byte, n.end_byte, parent=owner)
            self.items.append(path)
        rels, alive, ends = [], [], {}

        def endpoint(i):
            if i not in ends:
                ends[i] = self.element(nodes[i], rels[min(i, len(rels) - 1)] if rels else owner)
            return ends[i]

        for i, h in enumerate(hops):
            kn = h.child_by_field_name("kind")
            ident, labels = identifier(kn), labels_of(kn)
            has_record = kn.child_by_field_name("record") is not None
            bare = ident is not None and not labels and not has_record
            item = Item("arrow", ident, labels, None, nodes[i].start_byte, nodes[i + 1].end_byte, weak=bare,
                        parent=owner, arrow_kind=kn.type)
            ok = True
            if bare:
                item.props = {}
                self.weaks.append(item)
            else:
                item.props = self.props_of(kn)
                if item.props is None:
                    item.dropped, ok = True, False
                    if ident is not None:
                        self.invalid.add(ident)
                elif not self.register(item, (item.start, item.end)):
                    ok = False
            rels.append(item)
            alive.append(ok)
        for i, nd in enumerate(nodes):
            adj = [alive[j] for j in (i - 1, i) if 0 <= j < len(hops)]
            is_ref = nd.type == "node_pattern" and identifier(nd) is not None and not labels_of(nd) \
                and nd.child_by_field_name("record") is None and not nd.has_error
            if (is_ref and any(adj)) or (not is_ref and all(adj)):
                endpoint(i)
        for i in range(len(nodes)):
            if i not in ends:
                self.discard(nodes[i])
        for i, item in enumerate(rels):
            if not alive[i]:
                continue
            l, r = ends.get(i), ends.get(i + 1)
            for m in (l, r):
                if isinstance(m, Ref):
                    m.owners.append(item)
            item.members = [r, l] if item.arrow_kind == "left_arrow" else [l, r]
        for m in ends.values():
            if isinstance(m, Ref):
                m.owners = [o for o in m.owners if o is not None and o in rels]
        if path is not None:
            path.members = [r for r, a in zip(rels, alive) if a]
            if not all(alive):
                path.members.append(None)   # a dropped hop takes the path with it
            return path
        return rels[0] if alive[0] else None

    def annotated(self, n, owner):
        ann = n.child_by_field_name("annotations")
        ident, labels, pairs = None, [], []
        for a in ann.named_children:
            if a.type == "identified_annotation":
                ident, labels = identifier(a), labels_of(a)
            elif a.type == "property_annotation":
                pairs.append((text(a.child_by_field_name("key")), a.child_by_field_name("value"), a))
        errs = []
        entries = lower_props(pairs, errs)
        self.record_errors(errs)
        item = Item("annotation", ident, labels, entries, n.start_byte, n.end_byte, parent=owner)
        if entries is None:
            item.dropped = True
            if ident is not None and ident in self.ids:
                self.diag("duplicate-definition", "error", n.start_byte, n.end_byte,
                          f"`{ident}` is already defined; remove this definition or give it another identifier.")
            elif ident is not None:
                self.invalid.add(ident)
            self.discard(n.child_by_field_name("elements"))
            return None
        if not self.register(item, (n.start_byte, n.end_byte)):
            self.discard(n.child_by_field_name("elements"))
            return None
        item.members = [self.element(n.child_by_field_name("elements"), item)]
        return item

    def collect(self, root):
        rec = root.child_by_field_name("root")
        if rec is not None and not rec.has_error:
            errs = []
            entries = {}
            before = 0
            for key, vnode, enode in pairs_of([c for c in rec.named_children if c.type == "record_property"]):
                if key in entries:
                    errs.append(("duplicate-key", enode.start_byte, enode.end_byte, f"Remove or rename the repeated key `{key}`."))
                    continue
                n0 = len(errs)
                try:
                    v = lower_value(vnode, errs)
                    if len(errs) == n0:
                        entries[key] = v
                except ValueError_ as ex:
                    errs.append((ex.code, ex.node.start_byte, ex.node.end_byte, f"Change the value of `{key}`: {ex.message}"))
            self.record_errors(errs)
            self.header = entries     # the valid entries are kept (ADR-003 2.2)
        for c in root.named_children:
            if rec is not None and c.id == rec.id:
                continue
            if c.type in ("node_pattern", "subject_pattern", "relationship_pattern", "annotated_pattern"):
                self.element(c, None)
        self.syntax_errors(root)

    def syntax_errors(self, n):
        if n.type == "ERROR":
            self.diag("syntax-error", "error", n.start_byte, n.end_byte, "Fix or remove the text the parser could not read.")
            return
        if n.is_missing:
            self.diag("missing-token", "error", n.start_byte, n.end_byte, f"Add the missing `{n.type}`.")
        for c in n.children:
            self.syntax_errors(c)

    # ---- step 2: settle weak definitions, then resolve
    def settle(self):
        self.restating = []
        for w in self.weaks:
            existing = self.ids.get(w.id)
            if existing is None and w.id not in self.invalid:
                self.ids[w.id] = w
                self.items.append(w)
                continue
            if w.kind == "arrow" and existing is not None:
                self.restating.append((w, existing))
            else:
                w.dropped = True

    def target(self, m):
        if isinstance(m, Ref):
            m = m.resolved
        while m is not None and m.stands_for is not None:
            m = m.stands_for
        return m

    def alive_owner(self, r):
        return True      # a reference collected from a surviving definition resolves even if its owner is dropped later

    def drop(self, it):
        it.dropped = True
        if it.id is not None:
            self.invalid.add(it.id)

    def collection_cascade(self):
        """Rows with a member that was dropped while collecting (a duplicate, an invalid record) go first."""
        changed = True
        while changed:
            changed = False
            for it in self.items:
                if not it.dropped and any(m is None or (isinstance(m, Item) and m.dropped) for m in it.members):
                    self.drop(it)
                    changed = True

    def resolve_refs(self):
        for r in self.refs:
            if r.id in self.invalid:
                r.resolved = None
            elif r.id in self.ids:
                r.resolved = self.ids[r.id]
            elif not r.member:
                r.resolved = self.implicit.setdefault(r.id, Item("implicit", r.id, [], {}, r.start, r.end))
        for r in self.refs:
            if r.member and r.id not in self.invalid and r.id not in self.ids:
                r.resolved = self.implicit.get(r.id)
                if r.resolved is None:
                    self.diag("unresolved-member", "error", r.start, r.end,
                              f"Define `{r.id}` or remove it from the list of members.")

    def resolve_round(self):
        """Drop rows with an unresolved or dropped member. Returns True when something was dropped."""
        changed = False
        for it in self.items:
            if it.dropped:
                continue
            for m in it.members:
                t = self.target(m)
                if t is None or t.dropped:
                    self.drop(it)
                    changed = True
                    break
        return changed

    def resolve(self):
        self.collection_cascade()
        self.resolve_refs()
        for w, orig in self.restating:
            if (w.parent is not None and w.parent.dropped) or orig.dropped:
                w.dropped = True
                continue
            a = [self.target(m) for m in w.members]
            b = [self.target(m) for m in orig.members]
            if any(x is None for x in a):
                w.dropped = True
            elif not orig.members or a != b:
                w.dropped = True
                self.diag("endpoint-conflict", "error", w.start, w.end,
                          f"`{w.id}` is already written with other endpoints; make the endpoints agree or rename it.")
            else:
                w.stands_for = orig
        while self.resolve_round():
            pass
        # implicit rows and warnings: the first node reference to each identifier
        self.implicit_order = []
        for r in self.refs:
            if not r.member and r.resolved is not None and r.resolved.kind == "implicit":
                if r.resolved not in self.implicit_order:
                    self.implicit_order.append(r.resolved)
                    self.diag("unresolved-reference", "warning", r.start, r.end,
                              f"Define `{r.id}` with a labeled or property node, or ignore this warning.")

    # ---- step 3: break containment cycles
    def cycles(self):
        while True:
            state, stack, found = {}, [], None

            def visit(i):
                nonlocal found
                state[i] = 1
                stack.append(i)
                for m in i.members:
                    t = self.target(m)
                    if t is None or t.dropped or not t.members:
                        continue
                    if state.get(t) == 1:
                        found = stack[stack.index(t):]
                        return True
                    if t not in state and visit(t):
                        return True
                stack.pop()
                state[i] = 2
                return False

            for i in self.items:
                if not i.dropped and i.members and i not in state and visit(i):
                    break
            if not found:
                return
            worst = max(found, key=lambda x: x.start)
            self.diag("containment-cycle", "error", worst.start, worst.end,
                      "Remove one of the members so that no element contains itself.")
            for i in found:
                self.drop(i)
            while self.resolve_round():
                pass

    # ---- step 4: number and emit
    def emit(self):
        defined = sorted((i for i in self.items if not i.dropped), key=lambda i: (i.start, RANK.get(i.kind, 2)))
        order = defined + self.implicit_order
        row = {id(i): n + 1 for n, i in enumerate(order)}
        rows = [(None, [], as_map(self.header), [])]
        for i in order:
            rows.append((i.id, list(i.labels), as_map(i.props or {}), [row[id(self.target(m))] for m in i.members]))
        return rows


def line_col(src_bytes, off):
    bom = 3 if src_bytes.startswith(b"\xef\xbb\xbf") else 0
    off = min(off, len(src_bytes))
    ls = src_bytes.rfind(b"\n", 0, off) + 1
    line = src_bytes.count(b"\n", 0, ls) + 1
    return line, off - (ls if line > 1 else bom) + 1


def lower(src):
    raw = src.encode("utf-8")
    lw = Lowerer()
    lw.collect(_PARSER.parse(raw).root_node)
    lw.settle()
    lw.resolve()
    lw.cycles()
    rows = lw.emit()
    diags = sorted(lw.diags, key=lambda d: (d[2], d[0]))
    return rows, [(c, s, a, b, *line_col(raw, a), h) for c, s, a, b, h in diags]
