#!/usr/bin/env python3
"""Relations on Postgres against a separate three-valued evaluator, plus LATERAL pages, reference joins, pg_constraint checks and benchmarks.

    python3 -I postgres_relations.py                 runs against a private Postgres cluster (or PGHOST if set)
    python3 -I postgres_relations.py emit out.sql    writes the psql script to out.sql without running it
    python3 -I postgres_relations.py bench           measures EXISTS vs IN (SELECT ...) at 20k and 300k rows locally

Imports the world, links, rule and evaluator from relations.py and diff.py. No `IS TRUE` stands in Postgres brackets.
Each flag puts one error back, which this test must see as wrong rows:
  --no-guard, --not-exists, --not-in, --bare, --first-part, --count-entries, --count-one-part,
  --no-collation, --bare-set, --guard-outside, --open-join, --limit-outside."""
import functools, os, random, re, shutil, signal, statistics, subprocess, sys, tempfile, time

sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))
import diff as d
import postgres as pg
import relations as rel
from diff import A, N, NOT, cmp, join, ordered
from relations import (
    CODES, COLS, GUARD, KEY, LINKS, LISTS, ONES, TABLE, TEXT,
    Mapping, choose, ev, formula, related, visible, world,
)

FLAGS = (
    "no-guard", "not-exists", "not-in", "bare", "first-part", "count-entries",
    "count-one-part", "no-collation", "bare-set", "one-side-collation",
    "guard-outside", "open-join", "limit-outside",
)
(
    NO_GUARD, NOT_EXISTS, NOT_IN, BARE, FIRST_PART, COUNT_ENTRIES,
    COUNT_ONE_PART, NO_COLLATION, BARE_SET, ONE_SIDE_COLLATION,
    GUARD_OUTSIDE, OPEN_JOIN, LIMIT_OUTSIDE,
) = ("--" + f in sys.argv for f in FLAGS)

DDL = '''CREATE TEMP TABLE "p"("id" int8 PRIMARY KEY, "n" int8, "s" text COLLATE "ci", "vis" int8 NOT NULL, "code" text NOT NULL COLLATE "ci");
CREATE TEMP TABLE "s"("a" int8 NOT NULL, "b" int8 NOT NULL, "n" int8, "s" text, "vis" int8 NOT NULL, "code" text COLLATE "ci", PRIMARY KEY ("a", "b"));
CREATE TEMP TABLE "t"("id" int8 PRIMARY KEY, "n" int8, "s" text COLLATE "ci", "vis" int8 NOT NULL, "p_id" int8, "up_id" int8, "own_id" int8 UNIQUE, "s_a" int8, "s_b" int8, "lo" int8 NOT NULL, "hi" int8 NOT NULL, "p_code" text COLLATE "ci");
CREATE TEMP TABLE "t_p"("t_id" int8 NOT NULL, "position" int8 NOT NULL, "p_id" int8 NOT NULL, PRIMARY KEY ("t_id", "position"));
CREATE TEMP TABLE "s_p"("s_a" int8 NOT NULL, "s_b" int8 NOT NULL, "position" int8 NOT NULL, "p_id" int8 NOT NULL, PRIMARY KEY ("s_a", "s_b", "position"));
CREATE TEMP TABLE "t_line"("t_id" int8 NOT NULL, "position" int8 NOT NULL, "n" int8, "s" text, "s_a" int8, "s_b" int8, PRIMARY KEY ("t_id", "position"));
CREATE INDEX t_by_p ON "t"("p_id", "n", "id");
CREATE INDEX t_by_up ON "t"("up_id");
CREATE INDEX t_p_back ON "t_p"("p_id", "t_id");
CREATE INDEX t_by_s ON "t"("s_a", "s_b");
CREATE INDEX t_line_back ON "t_line"("s_a", "s_b", "t_id");
CREATE INDEX p_code ON "p"("code" COLLATE "C");
CREATE INDEX t_vis ON "t"("vis", "n", "id");
CREATE INDEX p_vis ON "p"("vis", "n", "id");'''

class Ctx:
    def __init__(self, mapping):
        self.alias = 0
        self.map = mapping
        self.rows = {}

def lit(v):
    if v is None: return "NULL"
    if isinstance(v, str): return pg.lit_text(v)
    return pg.lit_int8(v)

def col(a, m, allow_bare=True):
    return f'"{m}"' if (BARE and allow_bare) else f'{a}."{m}"'

def outer(a, m, allow_bare=True, collate=True):
    return col(a, m, allow_bare) + (' COLLATE "C"' if collate and m in TEXT and not NO_COLLATION else "")

def inner_col(a, m, allow_bare=True):
    return col(a, m, allow_bare) + (' COLLATE "C"' if m in TEXT and not NO_COLLATION and not ONE_SIDE_COLLATION else "")

def pair(q, mine, op, a, its, allow_bare=True):
    if op == "=":
        return f"{inner_col(a, its, allow_bare)} = {outer(q, mine, allow_bare)}"
    (s, e), (t, u) = [col(q, m, allow_bare) for m in mine], [col(a, m, allow_bare) for m in its]
    if op == "overlaps":
        return f"({s} < {u} OR {s} <= {t}) AND ({t} < {e} OR {t} <= {s})"
    return f"{s} <= {t} AND {u} <= {e} AND ({t} < {e} OR {t} <= {s})"

def rest(*xs):
    """Postgres brackets carry no IS TRUE."""
    return [f"({x})" for x in xs if x != A]

def side(xs):
    return xs[0] if len(xs) == 1 else f"({', '.join(xs)})"

def table(o, l, q, allow_bare=True):
    o.alias += 1
    a = f'"lv{o.alias}"'
    me = o.alias
    frm = f'"{TABLE[l["to"]]}" AS {a}'
    cut = 1 if FIRST_PART else None
    if not l["by"]:
        ps = l["pairs"][:cut]
        on = [pair(q, m, op, a, i, allow_bare) for m, op, i in ps]
        mine = [outer(q, m, allow_bare) for m, _, _ in ps]
        its = [inner_col(a, i, allow_bare) for _, _, i in ps]
        return frm, on, me, (mine, its)
    child, holder, item, _ = LISTS[l["by"]]
    o.alias += 1
    j = f'"lv{o.alias}"'
    mine, its = (item, holder) if l["back"] else (holder, item)
    # Keep JOIN tables aliased under --bare so --bare causes silent inner-table capture (wrong rows), not ambiguous_column.
    join_on = " AND ".join(f"{col(a, k, False)} = {col(j, c, False)}" for c, k in its[:cut])
    return (
        f'"{child}" AS {j} JOIN {frm} ON {join_on}',
        [f"{col(j, c, False)} = {col(q, k, allow_bare)}" for c, k in mine[:cut]],
        me,
        ([col(q, k, allow_bare) for _, k in mine[:cut]], [col(j, c, False) for c, _ in mine[:cut]]),
    )

def sql(o, f, neg, t, raw=False, allow_bare=True):
    k = f[0]
    q = f'"lv{t}"'
    if k == "not": return sql(o, f[1], not neg, t, raw, allow_bare)
    if k in ("and", "or"):
        return join("AND" if (k == "and") != neg else "OR", [sql(o, x, neg, t, raw, allow_bare) for x in f[1]])
    if k in ("is", "found", "any", "all", "count"):
        l = LINKS[f[1]]
        frm, on, me, (mine, its) = table(o, l, q, allow_bare=allow_bare)
        a = f'"lv{me}"'
        sub_bare = allow_bare and not l["by"]
        guard = A if raw or NO_GUARD or l["to"] not in GUARD else sql(o, GUARD[l["to"]], False, me, True, sub_bare)

        def sub(*xs, what="1", end=()):
            conds = on + rest(*xs) + list(end)
            return f"SELECT {what} FROM {frm} WHERE " + " AND ".join(conds)

        def as_set(p):
            body_conds = rest(guard, p)
            where_s = " AND ".join(body_conds) if body_conds else "true"
            lhs_cols, rhs_cols = mine, its
            if len(mine) > 1 and BARE_SET:
                lhs_cols = [x.replace(' COLLATE "C"', "") for x in mine]
                rhs_cols = [x.replace(' COLLATE "C"', "") for x in its]
            return f"{side(lhs_cols)} {'NOT ' if neg else ''}IN (SELECT {', '.join(rhs_cols)} FROM {frm} WHERE {where_s})"

        if k == "count":
            what = f'({sub(guard, what="count(*)")})'
            if l["by"] and l["back"] and COUNT_ONE_PART:
                what = f'({sub(guard, what="count(DISTINCT " + col(a, KEY[l["to"]][0], False) + ")")})'
            elif l["by"] and l["back"] and not COUNT_ENTRIES:
                child, holder, item, _ = LISTS[l["by"]]
                o.alias += 2
                j, one = f'"lv{o.alias - 1}"', f'"lv{o.alias}"'
                once = (
                    f'SELECT DISTINCT {", ".join(col(j, c, False) for c, _ in holder)} FROM "{child}" AS {j} WHERE '
                    + " AND ".join(f"{col(j, c, False)} = {col(q, k, allow_bare)}" for c, k in item)
                )
                g_conds = rest(guard)
                g_where = (" WHERE " + " AND ".join(g_conds)) if g_conds else ""
                what = (
                    f'(SELECT count(*) FROM ({once}) AS {one} JOIN "{TABLE[l["to"]]}" AS {a} ON '
                    + " AND ".join(f"{col(a, k, False)} = {col(one, c, False)}" for c, k in holder)
                    + g_where + ")"
                )
            return f"{what} {NOT[f[2]] if neg else f[2]} {lit(f[3])}"

        if k == "found":
            return ("NOT " if neg else "") + f"EXISTS ({sub(guard)})"

        if k == "is":
            p = sql(o, f[2], neg and not NOT_EXISTS, me, raw, sub_bare)
            if NOT_EXISTS and neg:
                return A if p == N else f"NOT EXISTS ({sub(guard, p)})"
            if p == N:
                return N
            text, _hide, why = choose(o, f[1], f[2], neg, raw)
            o.rows[why] = o.rows.get(why, 0) + 1
            neg = False
            return as_set(p) if text == "set" else f"EXISTS ({sub(guard, p)})"

        p = sql(o, f[2], False, me, raw, sub_bare)
        if k == "any" and p != N and all(op == "=" for _, op, _ in l["pairs"]):
            text, _hide, why = choose(o, f[1], f[2], False, raw)
            why = why if not neg else "a negated any"
            o.rows[why] = o.rows.get(why, 0) + 1
            if NOT_IN if neg else text == "set":
                return as_set(p)
        elif k != "any":
            o.rows["all"] = o.rows.get("all", 0) + 1
        if k == "any":
            got = N if p == N else f"EXISTS ({sub(guard, p)})"
        else:
            got = A if p == A else f"NOT EXISTS ({sub(guard)})" if p == N else f"NOT EXISTS ({sub(guard, end=[f'({p}) IS NOT TRUE'])})"
        if got in (A, N):
            return (N if got == A else A) if neg else got
        return got if not neg else got[4:] if got.startswith("NOT ") else "NOT " + got

    m = f[1]
    x = col(q, m, allow_bare)
    there = f"{x} IS NOT NULL"
    is_txt = m in TEXT
    if k == "null":
        return f"{x} IS {'NOT ' if neg else ''}NULL"
    if k == "cmp":
        eff = NOT[f[3]] if neg else f[3]
        lhs = x + (' COLLATE "C"' if is_txt and not NO_COLLATION else "")
        return f"{lhs} {eff} {lit(f[2])}"
    if k == "in":
        if not f[2]:
            return A if neg else N
        lhs = x + (' COLLATE "C"' if is_txt and not NO_COLLATION else "")
        if is_txt:
            arr = pg.lit_array_raw("text", f[2], pg.arr_quote)
        else:
            arr = pg.lit_array_raw("int8", f[2], lambda v: str(int(v)))
        return f"{lhs} {'<> ALL' if neg else '= ANY'}({arr})"
    # starts
    if not f[2]:
        return pg.folded(True, neg, there)
    end = d.after(f[2])
    lhs = x + (' COLLATE "C"' if not NO_COLLATION else "")
    bs = [(">=", f[2])] + ([("<", end)] if end else [])
    return join("OR" if neg else "AND", [f"{lhs} {NOT[op] if neg else op} {lit(v)}" for op, v in bs])

def bare_and(p):
    return "" if p == A else " AND false" if p == N else f" AND ({p})"

def order_pg(keys):
    """Postgres ORDER BY: engine default is Largest (ASC -> NULLS LAST, DESC -> NULLS FIRST)."""
    parts = []
    for x, null, desc, first, is_txt in keys:
        c = x + (' COLLATE "C"' if is_txt and not NO_COLLATION else "")
        d_s = " DESC" if desc else ""
        n_s = "" if not null or first == desc else (" NULLS FIRST" if first else " NULLS LAST")
        parts.append(c + d_s + n_s)
    return ", ".join(parts)

def seek_pg(keys, at):
    if not any(k[1] for k in keys) and len({k[2] for k in keys}) == 1:
        lhs = ", ".join(k[0] + (' COLLATE "C"' if k[4] and not NO_COLLATION else "") for k in keys)
        rhs = ", ".join(lit(v) for v in at)
        return f"({lhs}) {'<' if keys[0][2] else '>'} ({rhs})"
    out = N
    for (x, null, desc, first, is_txt), v in reversed(list(zip(keys, at))):
        cx = x + (' COLLATE "C"' if is_txt and not NO_COLLATION else "")
        if v is None:
            later, tie = (f"{x} IS NOT NULL" if first else N), f"{x} IS NULL"
        else:
            later = join("OR", [f"{cx} {'<' if desc else '>'} {lit(v)}"] + ([f"{x} IS NULL"] if null and not first else []))
            tie = f"{cx} = {lit(v)}"
        out = join("OR", [later, join("AND", [tie, out])])
    return out

def seek_lateral_expr(keys, at_exprs):
    """Seek expression against per-parent token columns coming from the LATERAL input alias."""
    out = N
    for (x, null, desc, first, is_txt), aex in reversed(list(zip(keys, at_exprs))):
        cx = x + (' COLLATE "C"' if is_txt and not NO_COLLATION else "")
        op = "<" if desc else ">"
        if not null:
            later = f"{cx} {op} {aex}"
            tie = f"{cx} = {aex}"
        else:
            when_v_null = (f"{x} IS NOT NULL" if first else "false")
            when_v_some = f"({cx} {op} {aex}" + (f" OR {x} IS NULL)" if not first else ")")
            later = f"(CASE WHEN {aex} IS NULL THEN {when_v_null} ELSE {when_v_some} END)"
            tie = f"((({aex} IS NULL) AND ({x} IS NULL)) OR ({cx} = {aex}))"
        out = join("OR", [later, join("AND", [tie, out])])
    return out

def compared(ks):
    return functools.cmp_to_key(lambda a, b: ordered(dict(enumerate(a)), dict(enumerate(b)), [(i, k[2], k[3]) for i, k in enumerate(ks)]))

def load_world_sql(out, w):
    out.append('DELETE FROM "t_line"; DELETE FROM "s_p"; DELETE FROM "t_p"; DELETE FROM "t"; DELETE FROM "s"; DELETE FROM "p";')
    for e, rlist in w.items():
        if not rlist: continue
        cs = COLS[e]
        col_list = ", ".join(f'"{c}"' for c in cs)
        vals = ", ".join("(" + ", ".join(lit(r[c]) for c in cs) + ")" for r in rlist)
        out.append(f'INSERT INTO "{TABLE[e]}"({col_list}) VALUES {vals};')
        tp_vals = [f"({lit(r['id'])}, {lit(i)}, {lit(k)})" for r in rlist for i, k in enumerate(r.get("tags", []))]
        if tp_vals:
            out.append(f'INSERT INTO "t_p"("t_id", "position", "p_id") VALUES {", ".join(tp_vals)};')
        sp_vals = [f"({lit(r['a'])}, {lit(r['b'])}, {lit(i)}, {lit(k)})" for r in rlist for i, k in enumerate(r.get("marks", []))]
        if sp_vals:
            out.append(f'INSERT INTO "s_p"("s_a", "s_b", "position", "p_id") VALUES {", ".join(sp_vals)};')
        tl_vals = [
            f"({lit(r['id'])}, {lit(i)}, {lit(x['n'])}, {lit(x['s'])}, {lit(x['s_a'])}, {lit(x['s_b'])})"
            for r in rlist for i, x in enumerate(r.get("lines", []))
        ]
        if tl_vals:
            out.append(f'INSERT INTO "t_line"("t_id", "position", "n", "s", "s_a", "s_b") VALUES {", ".join(tl_vals)};')

def enc_cell(v):
    if v is None: return "~"
    if isinstance(v, str): return "s:" + v.encode("utf-8").hex()
    return str(v)

def sql_enc_expr(expr, is_txt):
    if is_txt:
        return f"coalesce('s:' || encode(convert_to({expr}, 'UTF8'), 'hex'), '~')"
    return f"coalesce(({expr})::text, '~')"

BATCH_SIZE = 25

def flush_checks(out, seq, batch):
    if not batch:
        return
    rows_sql = ",\n".join(
        f"('{tag}', '{want_str}', nextval('{seq}'), array_to_string(ARRAY({query}), ';'))"
        for tag, query, want_str in batch
    )
    out.append(
        "SELECT 'wrong:' || _tag || '|' || _got || '|want:' || _want "
        f"FROM (VALUES\n{rows_sql}\n) AS _c(_tag, _want, _k, _got) "
        "WHERE _got <> _want;"
    )
    batch.clear()

def emit_check(out, seq, batch, tag, query, want_str):
    assert "'" not in tag and "'" not in want_str
    batch.append((tag, query, want_str))
    if len(batch) >= BATCH_SIZE:
        flush_checks(out, seq, batch)

# ------------------------------------------------------------------------------------------------ 1. relation filters
def add_relation_filters(out, g, counts, stats):
    out.append("CREATE TEMP SEQUENCE _n_rel;")
    total = kept = 0
    hits, forms = {}, {}

    def count_links(f):
        if f[0] in ("is", "found", "any", "all", "count"):
            hits[f[1]] = hits.get(f[1], 0) + 1
        for x in f[1:]:
            for y in (x if isinstance(x, list) else [x]):
                if isinstance(y, tuple) and y and isinstance(y[0], str):
                    count_links(y)

    for wi in range(100):
        if wi and wi % 25 == 0:
            out.append('VACUUM "t_line", "s_p", "t_p", "t", "s", "p";')
        w = world(g, 14, 8)
        out.append("BEGIN;")
        load_world_sql(out, w)
        qbatch = []
        for fi in range(600):
            e = g.choice("TTPPSS")
            f = formula(g, e, 4, 3)
            count_links(f)
            o = Ctx(Mapping(g))
            ks = KEY[e]
            guard = sql(o, GUARD[e], False, 0, True)
            p = sql(o, f, False, 0)
            asked = g.sample(w[e], min(3, len(w[e]))) if o.map.by_key else w[e]
            if o.map.by_key:
                if not asked:
                    keys_sql = " AND false"
                elif len(ks) == 1:
                    arr = pg.lit_array_raw("int8", [r[ks[0]] for r in asked], lambda v: str(int(v)))
                    keys_sql = f' AND "lv0"."{ks[0]}" = ANY({arr})'
                else:
                    vals = ", ".join("(" + ", ".join(lit(r[c]) for c in ks) + ")" for r in asked)
                    keys_sql = f' AND (({", ".join(f"\"lv0\".\"{c}\"" for c in ks)}) IN (VALUES {vals}))'
            else:
                keys_sql = ""
            for why, cnt in o.rows.items():
                forms[why] = forms.get(why, 0) + cnt
            want = sorted({tuple(r[c] for c in ks) for r in asked if visible(w, e, r) and ev(w, f, r) is True})
            want_s = ";".join(",".join(str(x) for x in row) for row in want)
            sel = " || ',' || ".join(f'"lv0"."{c}"::text' for c in ks)
            ord_s = ", ".join(f'"lv0"."{c}"' for c in ks)
            q = f'SELECT {sel} FROM "{TABLE[e]}" AS "lv0" WHERE ({guard}){keys_sql}{bare_and(p)} ORDER BY {ord_s}'
            emit_check(out, "_n_rel", qbatch, f"rel:{wi}:{fi}", q, want_s)
            total += 1
            kept += len(want)
        flush_checks(out, "_n_rel", qbatch)
        out.append("COMMIT;")
    out.append('VACUUM "t_line", "s_p", "t_p", "t", "s", "p";')
    out.append("SELECT 'count:rel:' || currval('_n_rel');")
    counts["rel"] = total
    stats["rel"] = (total, kept, forms, hits)

# ------------------------------------------------------------------------------------------------ 2. LATERAL pages per parent
def add_lateral_pages(out, g, counts, stats):
    out.append("CREATE TEMP SEQUENCE _n_lat;")
    child_links = ("ts", "downs", "s_ts", "codes", "parts", "whole", "peers", "same",
                   "tags_", "tagged", "marks_", "marked", "lines_", "lined")
    stmts = parents_total = empty_parents = 0
    for wi in range(25):
        w = world(g, 35, 8)
        out.append("BEGIN;")
        load_world_sql(out, w)
        qbatch = []
        for name in child_links:
            l = LINKS[name]
            e = l["to"]
            q_alias = '"lv0"'
            # Build sort keys (optional nullable n + entity key)
            ks = [("n", True, g.random() < 0.5, g.random() < 0.5, False)] * g.randrange(2)
            d_tail = ks[0][2] if ks else (g.random() < 0.5)
            for kcol in KEY[e]:
                ks.append((kcol, False, d_tail, True, False))
            f = formula(g, e, 2, 1)
            limit = g.randrange(1, 5)
            # Pick a shuffled batch of parents (including parents with 0 visible children, and repeats/arbitrary order)
            pool = list(w[l["frm"]])
            g.shuffle(pool)
            batch = pool[:min(len(pool), g.randrange(5, 11))]
            if not batch:
                continue

            # Walk BOTH directions (forward and flipped)
            for ks_dir in (ks, [(m, nl, not dd, not nf, txt) for m, nl, dd, nf, txt in ks]):
                keys_in = [(f'{q_alias}."{m}"', nl, dd, nf, txt) for m, nl, dd, nf, txt in ks_dir]
                keys_out = [(f'"_r"."c{i}"', nl, dd, nf, txt) for i, (_, nl, dd, nf, txt) in enumerate(ks_dir)]

                o = Ctx(Mapping(g))
                guard_s = sql(o, GUARD[e], False, 0, True)
                filt_s = sql(o, f, False, 0)

                # Determine parent key columns passed through unnest WITH ORDINALITY
                if l["by"]:
                    child, holder, item, _ = LISTS[l["by"]]
                    mine, its = (item, holder) if l["back"] else (holder, item)
                    p_cols = [k for _, k in mine]
                    p_types = ["int8" for _ in p_cols]
                    in_match = (
                        f"({', '.join(f'{q_alias}.\"{k}\"' for _, k in its)}) IN "
                        f"(SELECT {', '.join(f'\"lv1\".\"{c}\"' for c, _ in its)} FROM \"{child}\" AS \"lv1\" WHERE "
                        + " AND ".join(f'"lv1"."{c}" = "_p"."pk{idx}"' for idx, (c, _) in enumerate(mine))
                        + ")"
                    )
                else:
                    p_cols = [m for m, _, _ in l["pairs"]]
                    p_types = ["text" if m in TEXT else "int8" for m in p_cols]
                    in_match = " AND ".join(
                        f'{q_alias}."{its_c}"' + (' COLLATE "C"' if m in TEXT and not NO_COLLATION else "")
                        + f' = "_p"."pk{idx}"'
                        for idx, (m, _, its_c) in enumerate(l["pairs"])
                    )

                # Compute exact sorted visible children per parent
                per_parent = []
                for r in batch:
                    once = {tuple(x[k] for k in KEY[e]): x for x in related(w, l, r)}
                    vis_rows = [tuple(x[m] for m, *_ in ks_dir) for x in once.values()
                                if visible(w, e, x) and ev(w, f, x) is True]
                    vis_rows.sort(key=compared(keys_in))
                    per_parent.append(vis_rows)
                    if not vis_rows:
                        empty_parents += 1
                    parents_total += 1

                # (a) First page for all parents in ONE LATERAL statement, in parents' order
                p_arrays = []
                for idx, (pc, pt) in enumerate(zip(p_cols, p_types)):
                    vals = [r[pc] for r in batch]
                    if pt == "text":
                        p_arrays.append(pg.lit_array_raw("text", vals, pg.arr_quote))
                    else:
                        p_arrays.append(pg.lit_array_raw("int8", vals, lambda v: str(int(v))))
                p_col_names = ", ".join(f'"pk{idx}"' for idx in range(len(p_cols)))
                sel_in = ", ".join(f'{q_alias}."{m}" AS "c{i}"' for i, (m, *_) in enumerate(ks_dir))
                sel_out = '"_p"."_ord"::text || \':\' || ' + " || ',' || ".join(
                    sql_enc_expr(f'"_r"."c{i}"', txt) for i, (_, _, _, _, txt) in enumerate(ks_dir)
                )
                in_where = f"({in_match}) AND ({guard_s}){bare_and(filt_s)}"
                in_lim = "" if LIMIT_OUTSIDE else f" LIMIT {limit}"
                out_lim = f" LIMIT {limit}" if LIMIT_OUTSIDE else ""
                q_first = (
                    f'SELECT {sel_out} FROM unnest({", ".join(p_arrays)}) WITH ORDINALITY AS "_p"({p_col_names}, "_ord") '
                    f'CROSS JOIN LATERAL ('
                    f'SELECT {sel_in} FROM "{TABLE[e]}" AS {q_alias} WHERE {in_where} ORDER BY {order_pg(keys_in)}{in_lim}'
                    f') AS "_r" ORDER BY "_p"."_ord", {order_pg(keys_out)}{out_lim}'
                )
                want_first = []
                for ord_i, rows_p in enumerate(per_parent, 1):
                    for row in rows_p[:limit]:
                        want_first.append(f"{ord_i}:" + ",".join(enc_cell(v) for v in row))
                emit_check(out, "_n_lat", qbatch, f"lat1:{wi}:{name}:{stmts}", q_first, ";".join(want_first))
                stmts += 1

                # (b) Second page / from a token for each parent in ONE LATERAL statement
                has_tok = []
                tok_cols = [[] for _ in ks_dir]
                want_tok = []
                for ord_i, rows_p in enumerate(per_parent, 1):
                    if rows_p:
                        # Use last row of first page as token (or mid-list / untrusted token)
                        at = rows_p[min(limit, len(rows_p)) - 1]
                        has_tok.append(True)
                        for ci, v in enumerate(at):
                            tok_cols[ci].append(v)
                        page2 = [row for row in rows_p if compared(keys_in)(row) > compared(keys_in)(at)][:limit]
                        for row in page2:
                            want_tok.append(f"{ord_i}:" + ",".join(enc_cell(v) for v in row))
                    else:
                        # Empty parent: test both with no token and with an untrusted token
                        use_t = g.random() < 0.5
                        has_tok.append(use_t)
                        for ci, (_, nl, _, _, _) in enumerate(ks_dir):
                            tok_cols[ci].append(None if (nl and g.random() < 0.5) else 0)

                tok_arrays = list(p_arrays) + [pg.lit_array_raw("bool", has_tok, lambda b: "true" if b else "false")]
                tok_names = [f'"pk{idx}"' for idx in range(len(p_cols))] + ['"_ht"']
                at_exprs = []
                for ci, (m, _nl, _dd, _nf, txt) in enumerate(ks_dir):
                    tok_names.append(f'"_at{ci}"')
                    at_exprs.append(f'"_p"."_at{ci}"')
                    if txt:
                        tok_arrays.append(pg.lit_array_raw("text", tok_cols[ci], pg.arr_quote))
                    else:
                        tok_arrays.append(pg.lit_array_raw("int8", tok_cols[ci], lambda v: str(int(v))))
                seek_expr = seek_lateral_expr(keys_in, at_exprs)
                in_where_tok = f"{in_where} AND (NOT \"_p\".\"_ht\" OR ({seek_expr}))"
                q_tok = (
                    f'SELECT {sel_out} FROM unnest({", ".join(tok_arrays)}) WITH ORDINALITY AS "_p"({", ".join(tok_names)}, "_ord") '
                    f'CROSS JOIN LATERAL ('
                    f'SELECT {sel_in} FROM "{TABLE[e]}" AS {q_alias} WHERE {in_where_tok} ORDER BY {order_pg(keys_in)}{in_lim}'
                    f') AS "_r" ORDER BY "_p"."_ord", {order_pg(keys_out)}{out_lim}'
                )
                emit_check(out, "_n_lat", qbatch, f"lat2:{wi}:{name}:{stmts}", q_tok, ";".join(want_tok))
                stmts += 1
        flush_checks(out, "_n_lat", qbatch)
        out.append("COMMIT;")
    out.append('VACUUM "t_line", "s_p", "t_p", "t", "s", "p";')
    out.append("SELECT 'count:lat:' || currval('_n_lat');")
    counts["lat"] = stmts
    stats["lat"] = (stmts, parents_total, empty_parents)

# ------------------------------------------------------------------------------------------------ 3. order and members through references
def add_through_references(out, g, counts, stats):
    out.append("CREATE TEMP SEQUENCE _n_thr;")
    walks = steps = max_joins = checks = 0
    for wi in range(120):
        if wi and wi % 25 == 0:
            out.append('VACUUM "t_line", "s_p", "t_p", "t", "s", "p";')
        w = world(g, 25, 8)
        out.append("BEGIN;")
        load_world_sql(out, w)
        qbatch = []
        for _ in range(15):
            root = g.choice("TTP")
            q_alias = '"lv0"'

            def way(e):
                hops = []
                while ONES[e] and len(hops) < 3 and g.random() < (0.9 if not hops else 0.5):
                    hops.append(g.choice(ONES[e]))
                    e = LINKS[hops[-1]]["to"]
                return tuple(hops), g.choice(["n", "s"] + KEY[e])

            ways = list(dict.fromkeys(way(root) for _ in range(g.randrange(1, 4))))
            extra = [way(root) for _ in range(g.randrange(3))]
            f = formula(g, root, 2, 1)
            page_sz = g.randrange(1, 5)
            o = Ctx(Mapping(g))
            at_ = {(): q_alias}
            joins, outside = [], []
            for hops, _ in ways + extra:
                for i in range(1, len(hops) + 1):
                    if hops[:i] in at_: continue
                    l = LINKS[hops[i - 1]]
                    # Keep JOIN ON and outer filter aliased even under --bare so --bare causes silent capture in subqueries, not ambiguous_column.
                    frm, on, me, _ = table(o, l, at_[hops[:i - 1]], allow_bare=False)
                    at_[hops[:i]] = f'"lv{me}"'
                    g_ = sql(o, GUARD[l["to"]], False, me, True, allow_bare=False)
                    joins.append(f" LEFT JOIN {frm} ON " + " AND ".join(on + ([] if GUARD_OUTSIDE or OPEN_JOIN else rest(g_))))
                    if GUARD_OUTSIDE:
                        outside += rest(g_)
            name_expr = lambda x: f'{at_[x[0]]}."{x[1]}"'
            keys = []
            for x in ways:
                if x == ((), "id"): break
                keys.append((name_expr(x), x[0] != () or x[1] != "id", g.random() < 0.5, g.random() < 0.5, x[1] in TEXT))
            ways = ways[:len(keys)] + [((), "id")]
            keys.append((f'{q_alias}."id"', False, keys[-1][2] if keys else g.random() < 0.5, True, False))
            steps += sum(len(x[0]) for x in ways)
            max_joins = max(max_joins, len(joins))

            guard = sql(o, GUARD[root], False, 0, True, allow_bare=False)
            p = sql(o, f, False, 0, allow_bare=False)
            all_cols = [(k[0], k[4]) for k in keys] + [(name_expr(x), x[1] in TEXT) for x in extra]
            sel = " || ',' || ".join(sql_enc_expr(expr, txt) for expr, txt in all_cols)
            out_cond = "".join(" AND " + x for x in outside)
            base_from = f'FROM "{TABLE[root]}" AS {q_alias}{"".join(joins)} WHERE ({guard}){out_cond}{bare_and(p)}'

            def value(r, x):
                for h in x[0]:
                    r = next((t for t in related(w, LINKS[h], r) if visible(w, LINKS[h]["to"], t)), None)
                    if r is None: return None
                return r[x[1]]

            want = [tuple(value(r, x) for x in ways + extra) for r in w[root] if visible(w, root, r) and ev(w, f, r) is True]
            want.sort(key=compared(keys))
            enc_rows = lambda rs: ";".join(",".join(enc_cell(v) for v in row) for row in rs)

            # Walk page by page from beginning to end
            pos = None
            idx = 0
            while True:
                after = "" if pos is None else f" AND ({seek_pg(keys, pos)})"
                q = f"SELECT {sel} {base_from}{after} ORDER BY {order_pg(keys)} LIMIT {page_sz + 1}"
                slice_want = want[idx:idx + page_sz + 1]
                emit_check(out, "_n_thr", qbatch, f"thr:{walks}:{checks}", q, enc_rows(slice_want))
                checks += 1
                if len(slice_want) <= page_sz:
                    break
                pos = slice_want[page_sz - 1][:len(keys)]
                idx += page_sz

            # Seek from an untrusted position nobody issued
            at_pos = tuple(value(g.choice(w[root]), x) for x in ways)
            want_after = [r for r in want if compared(keys)(r[:len(keys)]) > compared(keys)(at_pos)]
            q_at = f"SELECT {sel} {base_from} AND ({seek_pg(keys, at_pos)}) ORDER BY {order_pg(keys)} LIMIT 1000"
            emit_check(out, "_n_thr", qbatch, f"thrat:{walks}:{checks}", q_at, enc_rows(want_after))
            checks += 1
            walks += 1
        flush_checks(out, "_n_thr", qbatch)
        out.append("COMMIT;")
    out.append("SELECT 'count:thr:' || currval('_n_thr');")
    counts["thr"] = checks
    stats["thr"] = (walks, checks, steps, max_joins)

# ------------------------------------------------------------------------------------------------ 4. pg_constraint check catalogue
def add_pg_constraint_checks(out, counts):
    """Verify pg_constraint (contype='c') name, convalidated, and conenforced (where supported) across DDL transitions."""
    out.append("""
CREATE TABLE "chk_t"(
    "id" int8 PRIMARY KEY,
    "amount" numeric CONSTRAINT "cribble amount u128" CHECK ("amount" >= 0 AND "amount" <= 340282366920938463463374607431768211455 AND min_scale("amount") = 0),
    "price" numeric CONSTRAINT "cribble price decimal(20,8)" CHECK ("price" >= -999999999999.99999999 AND "price" <= 999999999999.99999999 AND min_scale("price") <= 8),
    "taken at" int8 CONSTRAINT "cribble taken_at~0ae054bd unix-ms" CHECK ("taken at" IS NULL OR "taken at" >= -9223372036854775808),
    "state" int8 CONSTRAINT "cribble-values state" CHECK ("state" IN (1, 2)),
    "title" text CONSTRAINT "cribble title text max 200" CHECK (octet_length("title") <= 200)
);
INSERT INTO "chk_t" VALUES (1, '42'::numeric, '64250.5'::numeric, 1000, 1, 'hello');
CREATE TEMP SEQUENCE _n_cat;
CREATE TEMP TABLE _cat_log(step text, info text);
CREATE TEMP TABLE _cat_wrong(msg text);

DO $$
DECLARE
    vnum int := current_setting('server_version_num')::int;
    has_enforced boolean;
    snap text;
    want text;
    q text;
BEGIN
    SELECT EXISTS (
        SELECT 1 FROM pg_attribute
        WHERE attrelid = 'pg_catalog.pg_constraint'::regclass AND attname = 'conenforced' AND NOT attisdropped
    ) INTO has_enforced;
    IF (vnum >= 180000) <> has_enforced THEN
        INSERT INTO _cat_wrong VALUES ('wrong:cat:enforced_col|' || has_enforced::text || '|want:' || (vnum >= 180000)::text);
    END IF;

    IF has_enforced THEN
        q := $q$SELECT coalesce(string_agg(c.conname || ':' || c.convalidated::text || ':' || c.conenforced::text, ';' ORDER BY c.conname), '')
                FROM pg_constraint c WHERE c.conrelid = '"chk_t"'::regclass AND c.contype = 'c'$q$;
    ELSE
        q := $q$SELECT coalesce(string_agg(c.conname || ':' || c.convalidated::text, ';' ORDER BY c.conname), '')
                FROM pg_constraint c WHERE c.conrelid = '"chk_t"'::regclass AND c.contype = 'c'$q$;
    END IF;

    -- Step 1: initial constraints
    PERFORM nextval('_n_cat');
    EXECUTE q INTO snap;
    INSERT INTO _cat_log VALUES ('initial', snap);
    IF has_enforced THEN
        want := 'cribble amount u128:true:true;cribble price decimal(20,8):true:true;cribble taken_at~0ae054bd unix-ms:true:true;cribble title text max 200:true:true;cribble-values state:true:true';
    ELSE
        want := 'cribble amount u128:true;cribble price decimal(20,8):true;cribble taken_at~0ae054bd unix-ms:true;cribble title text max 200:true;cribble-values state:true';
    END IF;
    IF snap <> want THEN
        INSERT INTO _cat_wrong VALUES ('wrong:cat:initial|' || snap || '|want:' || want);
    END IF;

    -- Step 2: rename column ("amount" -> "total"); constraint keeps its old name, definition rewrites column
    ALTER TABLE "chk_t" RENAME COLUMN "amount" TO "total";
    PERFORM nextval('_n_cat');
    EXECUTE q INTO snap;
    INSERT INTO _cat_log VALUES ('after_rename', snap);
    IF snap <> want THEN
        INSERT INTO _cat_wrong VALUES ('wrong:cat:rename|' || snap || '|want:' || want);
    END IF;
    PERFORM 1 FROM pg_constraint WHERE conrelid = '"chk_t"'::regclass AND conname = 'cribble amount u128'
        AND pg_get_constraintdef(oid) LIKE '%total%';
    IF NOT FOUND THEN
        INSERT INTO _cat_wrong VALUES ('wrong:cat:rename_def|missing total in constraintdef');
    END IF;

    -- Step 3: drop constraint
    ALTER TABLE "chk_t" DROP CONSTRAINT "cribble price decimal(20,8)";
    PERFORM nextval('_n_cat');
    EXECUTE q INTO snap;
    INSERT INTO _cat_log VALUES ('after_drop', snap);
    IF has_enforced THEN
        want := 'cribble amount u128:true:true;cribble taken_at~0ae054bd unix-ms:true:true;cribble title text max 200:true:true;cribble-values state:true:true';
    ELSE
        want := 'cribble amount u128:true;cribble taken_at~0ae054bd unix-ms:true;cribble title text max 200:true;cribble-values state:true';
    END IF;
    IF snap <> want THEN
        INSERT INTO _cat_wrong VALUES ('wrong:cat:drop|' || snap || '|want:' || want);
    END IF;

    -- Step 4: add constraint as NOT VALID -> convalidated = false
    ALTER TABLE "chk_t" ADD CONSTRAINT "cribble price decimal(20,8)"
        CHECK ("price" >= -999999999999.99999999 AND "price" <= 999999999999.99999999 AND min_scale("price") <= 8) NOT VALID;
    PERFORM nextval('_n_cat');
    EXECUTE q INTO snap;
    INSERT INTO _cat_log VALUES ('after_not_valid', snap);
    IF has_enforced THEN
        want := 'cribble amount u128:true:true;cribble price decimal(20,8):false:true;cribble taken_at~0ae054bd unix-ms:true:true;cribble title text max 200:true:true;cribble-values state:true:true';
    ELSE
        want := 'cribble amount u128:true;cribble price decimal(20,8):false;cribble taken_at~0ae054bd unix-ms:true;cribble title text max 200:true;cribble-values state:true';
    END IF;
    IF snap <> want THEN
        INSERT INTO _cat_wrong VALUES ('wrong:cat:not_valid|' || snap || '|want:' || want);
    END IF;

    -- Step 5: validate constraint -> convalidated = true
    ALTER TABLE "chk_t" VALIDATE CONSTRAINT "cribble price decimal(20,8)";
    PERFORM nextval('_n_cat');
    EXECUTE q INTO snap;
    INSERT INTO _cat_log VALUES ('after_validate', snap);
    IF has_enforced THEN
        want := 'cribble amount u128:true:true;cribble price decimal(20,8):true:true;cribble taken_at~0ae054bd unix-ms:true:true;cribble title text max 200:true:true;cribble-values state:true:true';
    ELSE
        want := 'cribble amount u128:true;cribble price decimal(20,8):true;cribble taken_at~0ae054bd unix-ms:true;cribble title text max 200:true;cribble-values state:true';
    END IF;
    IF snap <> want THEN
        INSERT INTO _cat_wrong VALUES ('wrong:cat:validate|' || snap || '|want:' || want);
    END IF;
END $$;
SELECT 'catlog:' || step || ':' || info FROM _cat_log;
SELECT msg FROM _cat_wrong;
SELECT 'count:cat:' || currval('_n_cat');
""")
    counts["cat"] = 5

# ------------------------------------------------------------------------------------------------ build script
def build_script(schema="cribble_pg_relations", cleanup_schema=False):
    g = random.Random(4)
    out = [
        r"\set ON_ERROR_STOP on",
        "SET client_min_messages = warning;",
        "SET synchronous_commit = off;",
        "SET temp_buffers = '64MB';",
        "SET TimeZone = 'UTC';",
        "SET standard_conforming_strings = on;",
        "SELECT 'version:' || current_setting('server_version');",
        """DO $$
BEGIN
    IF current_setting('server_encoding') <> 'UTF8' THEN
        RAISE EXCEPTION 'expected UTF8 encoding, got %', current_setting('server_encoding');
    END IF;
    IF NOT ('a'::text < 'A'::text) OR ('a'::text COLLATE "C" < 'A'::text COLLATE "C") THEN
        RAISE EXCEPTION 'expected hostile default collation where a < A (en-US)';
    END IF;
END $$;""",
        f"DROP SCHEMA IF EXISTS {schema} CASCADE;",
        f"CREATE SCHEMA {schema};",
        f"SET search_path = {schema}, pg_catalog;",
        'CREATE COLLATION "ci" (provider = icu, locale = \'und-u-ks-level2\', deterministic = false);',
        DDL,
    ]
    counts, stats = {}, {}
    add_relation_filters(out, g, counts, stats)
    add_lateral_pages(out, g, counts, stats)
    add_through_references(out, g, counts, stats)
    add_pg_constraint_checks(out, counts)
    if cleanup_schema:
        out.append(f"DROP SCHEMA {schema} CASCADE;")
    script = "\n".join(out) + "\n"
    assert "\0" not in script
    return script, counts, stats

# ------------------------------------------------------------------------------------------------ local benchmark mode
BENCH_CASES = [
    # (label, sqlite_rule_choice, prep_decl, exists_sql, set_sql, exec_args)
    ("to one (projects): all pass, by range", "set", "(int8, text, text)",
     'SELECT "lv0"."id" FROM "issue" AS "lv0" WHERE "lv0"."tenant" = $1 AND EXISTS (SELECT 1 FROM "project" AS "lv1" WHERE "lv1"."id" = "lv0"."project_id" AND ("lv1"."tenant" = $1 AND "lv1"."name" COLLATE "C" >= $2 AND "lv1"."name" COLLATE "C" < $3)) ORDER BY "lv0"."opened" DESC, "lv0"."id" DESC LIMIT 50',
     'SELECT "lv0"."id" FROM "issue" AS "lv0" WHERE "lv0"."tenant" = $1 AND "lv0"."project_id" IN (SELECT "lv1"."id" FROM "project" AS "lv1" WHERE "lv1"."tenant" = $1 AND "lv1"."name" COLLATE "C" >= $2 AND "lv1"."name" COLLATE "C" < $3) ORDER BY "lv0"."opened" DESC, "lv0"."id" DESC LIMIT 50',
     "(1::int8, 'a'::text, 'z'::text)"),
    ("to one (projects): none passes, by contains", "set", "(int8, text)",
     'SELECT "lv0"."id" FROM "issue" AS "lv0" WHERE "lv0"."tenant" = $1 AND EXISTS (SELECT 1 FROM "project" AS "lv1" WHERE "lv1"."id" = "lv0"."project_id" AND ("lv1"."tenant" = $1 AND strpos("lv1"."name" COLLATE "C", $2) > 0)) ORDER BY "lv0"."opened" DESC, "lv0"."id" DESC LIMIT 50',
     'SELECT "lv0"."id" FROM "issue" AS "lv0" WHERE "lv0"."tenant" = $1 AND "lv0"."project_id" IN (SELECT "lv1"."id" FROM "project" AS "lv1" WHERE "lv1"."tenant" = $1 AND strpos("lv1"."name" COLLATE "C", $2) > 0) ORDER BY "lv0"."opened" DESC, "lv0"."id" DESC LIMIT 50',
     "(1::int8, 'zzz_nope'::text)"),
    ("to one (projects): 60 contains under OR", "set", "(int8, text)",
     'SELECT "lv0"."id" FROM "issue" AS "lv0" WHERE "lv0"."tenant" = $1 AND EXISTS (SELECT 1 FROM "project" AS "lv1" WHERE "lv1"."id" = "lv0"."project_id" AND ("lv1"."tenant" = $1 AND (' + " OR ".join(f'strpos("lv1"."name" COLLATE "C", $2 || \'{i}\') > 0' for i in range(60)) + '))) ORDER BY "lv0"."opened" DESC, "lv0"."id" DESC LIMIT 50',
     'SELECT "lv0"."id" FROM "issue" AS "lv0" WHERE "lv0"."tenant" = $1 AND "lv0"."project_id" IN (SELECT "lv1"."id" FROM "project" AS "lv1" WHERE "lv1"."tenant" = $1 AND (' + " OR ".join(f'strpos("lv1"."name" COLLATE "C", $2 || \'{i}\') > 0' for i in range(60)) + ')) ORDER BY "lv0"."opened" DESC, "lv0"."id" DESC LIMIT 50',
     "(1::int8, 'zzz_nope'::text)"),
    ("to one (projects): unique (tenant, name)", "set", "(int8, text)",
     'SELECT "lv0"."id" FROM "issue" AS "lv0" WHERE "lv0"."tenant" = $1 AND EXISTS (SELECT 1 FROM "project" AS "lv1" WHERE "lv1"."id" = "lv0"."project_id" AND ("lv1"."tenant" = $1 AND "lv1"."name" COLLATE "C" = $2)) ORDER BY "lv0"."opened" DESC, "lv0"."id" DESC LIMIT 50',
     'SELECT "lv0"."id" FROM "issue" AS "lv0" WHERE "lv0"."tenant" = $1 AND "lv0"."project_id" IN (SELECT "lv1"."id" FROM "project" AS "lv1" WHERE "lv1"."tenant" = $1 AND "lv1"."name" COLLATE "C" = $2) ORDER BY "lv0"."opened" DESC, "lv0"."id" DESC LIMIT 50',
     "(1::int8, 'p_00001'::text)"),
    ("to one (people, large): all pass", "exists", "(int8, text, text)",
     'SELECT "lv0"."id" FROM "issue" AS "lv0" WHERE "lv0"."tenant" = $1 AND EXISTS (SELECT 1 FROM "person" AS "lv1" WHERE "lv1"."id" = "lv0"."author_id" AND ("lv1"."tenant" = $1 AND "lv1"."name" COLLATE "C" >= $2 AND "lv1"."name" COLLATE "C" < $3)) ORDER BY "lv0"."opened" DESC, "lv0"."id" DESC LIMIT 50',
     'SELECT "lv0"."id" FROM "issue" AS "lv0" WHERE "lv0"."tenant" = $1 AND "lv0"."author_id" IN (SELECT "lv1"."id" FROM "person" AS "lv1" WHERE "lv1"."tenant" = $1 AND "lv1"."name" COLLATE "C" >= $2 AND "lv1"."name" COLLATE "C" < $3) ORDER BY "lv0"."opened" DESC, "lv0"."id" DESC LIMIT 50',
     "(1::int8, 'a'::text, 'z'::text)"),
    ("to one (people, large): none passes", "exists", "(int8, text)",
     'SELECT "lv0"."id" FROM "issue" AS "lv0" WHERE "lv0"."tenant" = $1 AND EXISTS (SELECT 1 FROM "person" AS "lv1" WHERE "lv1"."id" = "lv0"."author_id" AND ("lv1"."tenant" = $1 AND strpos("lv1"."name" COLLATE "C", $2) > 0)) ORDER BY "lv0"."opened" DESC, "lv0"."id" DESC LIMIT 50',
     'SELECT "lv0"."id" FROM "issue" AS "lv0" WHERE "lv0"."tenant" = $1 AND "lv0"."author_id" IN (SELECT "lv1"."id" FROM "person" AS "lv1" WHERE "lv1"."tenant" = $1 AND strpos("lv1"."name" COLLATE "C", $2) > 0) ORDER BY "lv0"."opened" DESC, "lv0"."id" DESC LIMIT 50',
     "(1::int8, 'zzz_nope'::text)"),
    ("to many (comments): rare author, selective", "set", "(int8, int8)",
     'SELECT "lv0"."id" FROM "issue" AS "lv0" WHERE "lv0"."tenant" = $1 AND EXISTS (SELECT 1 FROM "comment" AS "lv1" WHERE "lv1"."issue_id" = "lv0"."id" AND ("lv1"."tenant" = $1 AND "lv1"."author_id" = $2)) ORDER BY "lv0"."opened" DESC, "lv0"."id" DESC LIMIT 50',
     'SELECT "lv0"."id" FROM "issue" AS "lv0" WHERE "lv0"."tenant" = $1 AND "lv0"."id" IN (SELECT "lv1"."issue_id" FROM "comment" AS "lv1" WHERE "lv1"."tenant" = $1 AND "lv1"."author_id" = $2) ORDER BY "lv0"."opened" DESC, "lv0"."id" DESC LIMIT 50',
     "(1::int8, 999999::int8)"),
    ("to many (comments): busiest author (selective wrong)", "set", "(int8, int8)",
     'SELECT "lv0"."id" FROM "issue" AS "lv0" WHERE "lv0"."tenant" = $1 AND EXISTS (SELECT 1 FROM "comment" AS "lv1" WHERE "lv1"."issue_id" = "lv0"."id" AND ("lv1"."tenant" = $1 AND "lv1"."author_id" = $2)) ORDER BY "lv0"."opened" DESC, "lv0"."id" DESC LIMIT 50',
     'SELECT "lv0"."id" FROM "issue" AS "lv0" WHERE "lv0"."tenant" = $1 AND "lv0"."id" IN (SELECT "lv1"."issue_id" FROM "comment" AS "lv1" WHERE "lv1"."tenant" = $1 AND "lv1"."author_id" = $2) ORDER BY "lv0"."opened" DESC, "lv0"."id" DESC LIMIT 50',
     "(1::int8, 1::int8)"),
    ("to many (comments): all pass, by range", "exists", "(int8, int8)",
     'SELECT "lv0"."id" FROM "issue" AS "lv0" WHERE "lv0"."tenant" = $1 AND EXISTS (SELECT 1 FROM "comment" AS "lv1" WHERE "lv1"."issue_id" = "lv0"."id" AND ("lv1"."tenant" = $1 AND "lv1"."added" >= $2)) ORDER BY "lv0"."opened" DESC, "lv0"."id" DESC LIMIT 50',
     'SELECT "lv0"."id" FROM "issue" AS "lv0" WHERE "lv0"."tenant" = $1 AND "lv0"."id" IN (SELECT "lv1"."issue_id" FROM "comment" AS "lv1" WHERE "lv1"."tenant" = $1 AND "lv1"."added" >= $2) ORDER BY "lv0"."opened" DESC, "lv0"."id" DESC LIMIT 50',
     "(1::int8, 0::int8)"),
    ("to many (comments): none passes, by contains", "exists", "(int8, text)",
     'SELECT "lv0"."id" FROM "issue" AS "lv0" WHERE "lv0"."tenant" = $1 AND EXISTS (SELECT 1 FROM "comment" AS "lv1" WHERE "lv1"."issue_id" = "lv0"."id" AND ("lv1"."tenant" = $1 AND strpos("lv1"."body" COLLATE "C", $2) > 0)) ORDER BY "lv0"."opened" DESC, "lv0"."id" DESC LIMIT 50',
     'SELECT "lv0"."id" FROM "issue" AS "lv0" WHERE "lv0"."tenant" = $1 AND "lv0"."id" IN (SELECT "lv1"."issue_id" FROM "comment" AS "lv1" WHERE "lv1"."tenant" = $1 AND strpos("lv1"."body" COLLATE "C", $2) > 0) ORDER BY "lv0"."opened" DESC, "lv0"."id" DESC LIMIT 50',
     "(1::int8, 'zzz_nope'::text)"),
    ("equal members without index: 1 in 20 pass", "set", "(int8, int8)",
     'SELECT "lv0"."id" FROM "issue" AS "lv0" WHERE "lv0"."tenant" = $1 AND EXISTS (SELECT 1 FROM "tag_plain" AS "lv1" WHERE "lv1"."code" = "lv0"."tag_code" AND ("lv1"."tenant" = $1 AND "lv1"."flag" = $2)) ORDER BY "lv0"."opened" DESC, "lv0"."id" DESC LIMIT 50',
     'SELECT "lv0"."id" FROM "issue" AS "lv0" WHERE "lv0"."tenant" = $1 AND "lv0"."tag_code" IN (SELECT "lv1"."code" FROM "tag_plain" AS "lv1" WHERE "lv1"."tenant" = $1 AND "lv1"."flag" = $2) ORDER BY "lv0"."opened" DESC, "lv0"."id" DESC LIMIT 50',
     "(1::int8, 1::int8)"),
    ("equal members with index: 1 in 20 pass", "exists", "(int8, int8)",
     'SELECT "lv0"."id" FROM "issue" AS "lv0" WHERE "lv0"."tenant" = $1 AND EXISTS (SELECT 1 FROM "tag_idx" AS "lv1" WHERE "lv1"."code" = "lv0"."tag_code" AND ("lv1"."tenant" = $1 AND "lv1"."flag" = $2)) ORDER BY "lv0"."opened" DESC, "lv0"."id" DESC LIMIT 50',
     'SELECT "lv0"."id" FROM "issue" AS "lv0" WHERE "lv0"."tenant" = $1 AND "lv0"."tag_code" IN (SELECT "lv1"."code" FROM "tag_idx" AS "lv1" WHERE "lv1"."tenant" = $1 AND "lv1"."flag" = $2) ORDER BY "lv0"."opened" DESC, "lv0"."id" DESC LIMIT 50',
     "(1::int8, 1::int8)"),
    ("relation in guard: one issue by key", "exists", "(int8, int8)",
     'SELECT "lv0"."id" FROM "issue" AS "lv0" WHERE "lv0"."id" = $2 AND "lv0"."tenant" = $1 AND EXISTS (SELECT 1 FROM "project" AS "lv1" WHERE "lv1"."id" = "lv0"."project_id" AND "lv1"."tenant" = $1) ORDER BY "lv0"."opened" DESC, "lv0"."id" DESC LIMIT 50',
     'SELECT "lv0"."id" FROM "issue" AS "lv0" WHERE "lv0"."id" = $2 AND "lv0"."tenant" = $1 AND "lv0"."project_id" IN (SELECT "lv1"."id" FROM "project" AS "lv1" WHERE "lv1"."tenant" = $1) ORDER BY "lv0"."opened" DESC, "lv0"."id" DESC LIMIT 50',
     "(1::int8, 1::int8)"),
]

def run_bench():
    """Measure EXISTS vs IN (SELECT ...) at 20k and 300k issues, 1 and 1000 tenants, without and with ANALYZE."""
    initdb, pg_ctl, psql = pg.find_pg_bin("initdb"), pg.find_pg_bin("pg_ctl"), pg.find_pg_bin("psql")
    pgdir = tempfile.mkdtemp(prefix="lvpg.", dir="/private/tmp")
    data = os.path.join(pgdir, "data")
    log = os.path.join(pgdir, "pg.log")
    started = False

    def cleanup():
        nonlocal started
        if started:
            subprocess.run([pg_ctl, "-D", data, "-m", "immediate", "stop"],
                           stdout=subprocess.DEVNULL, stderr=subprocess.DEVNULL)
            started = False
        shutil.rmtree(pgdir, ignore_errors=True)

    try:
        subprocess.run([initdb, "-D", data, "-U", "postgres",
                        "--encoding=UTF8", "--locale-provider=icu", "--icu-locale=en-US", "--no-sync"],
                       check=True, stdout=subprocess.DEVNULL, stderr=subprocess.PIPE, text=True)
        # autovacuum=off ensures "no stats" truly has empty pg_statistic!
        subprocess.run([pg_ctl, "-D", data, "-l", log,
                        "-o", f"-c listen_addresses='' -k {pgdir} -c fsync=off -c synchronous_commit=off -c full_page_writes=off -c autovacuum=off -c shared_buffers=256MB -c work_mem=32MB",
                        "start"],
                       check=True, stdout=subprocess.DEVNULL, stderr=subprocess.PIPE, text=True)
        started = True

        def run_sql(sql_text):
            r = subprocess.run([psql, "-X", "-q", "-t", "-A", "-h", pgdir, "-U", "postgres", "-d", "postgres"],
                               input=sql_text, capture_output=True, text=True)
            if r.returncode != 0:
                raise RuntimeError(f"bench psql failed:\n{r.stderr}")
            return r.stdout

        ver = run_sql("SELECT current_setting('server_version');").strip()
        print(f"Benchmark on PostgreSQL {ver} (bound generic plans, median of 3 runs, ms)")
        print("Format per cell: EXISTS / set (bold/star = SQLite rule choice; >10x flagged)\n")

        for n_issues in (20_000, 300_000):
            n_projects = 2_000 if n_issues == 20_000 else 20_000
            n_people = 50_000 if n_issues == 20_000 else 300_000
            n_comments = n_issues * 3
            n_tags = 2_000 if n_issues == 20_000 else 10_000
            for n_tenants in (1_000, 1):
                setup = f"""
\\set ON_ERROR_STOP on
SET client_min_messages = warning;
DROP SCHEMA IF EXISTS bench CASCADE;
CREATE SCHEMA bench;
SET search_path = bench, pg_catalog;
CREATE TABLE "project"("id" int8 PRIMARY KEY, "tenant" int8 NOT NULL, "name" text NOT NULL);
CREATE TABLE "person"("id" int8 PRIMARY KEY, "tenant" int8 NOT NULL, "name" text NOT NULL);
CREATE TABLE "issue"("id" int8 PRIMARY KEY, "tenant" int8 NOT NULL, "opened" int8 NOT NULL, "project_id" int8 NOT NULL, "author_id" int8 NOT NULL, "tag_code" int8 NOT NULL);
CREATE TABLE "comment"("id" int8 PRIMARY KEY, "tenant" int8 NOT NULL, "issue_id" int8 NOT NULL, "author_id" int8 NOT NULL, "added" int8 NOT NULL, "body" text NOT NULL);
CREATE TABLE "tag_plain"("id" int8 PRIMARY KEY, "tenant" int8 NOT NULL, "code" int8 NOT NULL, "flag" int8 NOT NULL);
CREATE TABLE "tag_idx"("id" int8 PRIMARY KEY, "tenant" int8 NOT NULL, "code" int8 NOT NULL, "flag" int8 NOT NULL);

INSERT INTO "project"
  SELECT i, ((i - 1) % {n_tenants}) + 1, 'p_' || to_char(i, 'FM00000')
  FROM generate_series(1, {n_projects}) i;
INSERT INTO "person"
  SELECT i, ((i - 1) % {n_tenants}) + 1, 'u_' || to_char(i, 'FM000000')
  FROM generate_series(1, {n_people}) i;
INSERT INTO "issue"
  SELECT i, ((i - 1) % {n_tenants}) + 1, i,
         (((i - 1) / {n_tenants}) % ({n_projects} / {n_tenants})) * {n_tenants} + ((i - 1) % {n_tenants}) + 1,
         (((i - 1) / {n_tenants}) % ({n_people} / {n_tenants})) * {n_tenants} + ((i - 1) % {n_tenants}) + 1,
         (i % 200) + 1
  FROM generate_series(1, {n_issues}) i;
INSERT INTO "comment"
  SELECT i, (((i - 1) / 3) % {n_tenants}) + 1, ((i - 1) / 3) + 1,
         CASE WHEN i = 3 THEN 999999 WHEN i % 5 = 0 THEN 1 ELSE (i % 5000) + 2 END,
         i, 'body_' || i
  FROM generate_series(1, {n_comments}) i;
INSERT INTO "tag_plain"
  SELECT i, ((i - 1) % {n_tenants}) + 1, (i % 200) + 1, CASE WHEN i % 20 = 0 THEN 1 ELSE 0 END
  FROM generate_series(1, {n_tags}) i;
INSERT INTO "tag_idx" SELECT * FROM "tag_plain";

CREATE UNIQUE INDEX proj_tn ON "project"("tenant", "name" COLLATE "C");
CREATE INDEX proj_t ON "project"("tenant", "id");
CREATE INDEX person_t ON "person"("tenant", "id");
CREATE INDEX issue_ord ON "issue"("tenant", "opened" DESC, "id" DESC);
CREATE INDEX comment_issue ON "comment"("issue_id", "tenant", "added");
CREATE INDEX comment_author ON "comment"("author_id", "issue_id");
CREATE INDEX comment_t ON "comment"("tenant", "issue_id");
CREATE INDEX tag_idx_code ON "tag_idx"("code", "tenant", "flag");
CREATE INDEX tag_plain_t ON "tag_plain"("tenant", "flag");
"""
                run_sql(setup)
                results = {}
                for with_stats in (False, True):
                    if with_stats:
                        run_sql("SET search_path = bench, pg_catalog; ANALYZE project, person, issue, comment, tag_plain, tag_idx;")
                    times = {}
                    for ci, (lbl, _rule, pdecl, ex_sql, set_sql, args) in enumerate(BENCH_CASES):
                        for kind, q_sql in (("ex", ex_sql), ("set", set_sql)):
                            # Cap each query at 3000 ms so pathological plans are reported as >3000 ms cleanly.
                            ms_list = []
                            timed_out = False
                            for run_i in range(4):  # 1 warmup + 3 timed runs
                                stmt = (
                                    "\\set ON_ERROR_STOP on\n"
                                    "SET search_path = bench, pg_catalog;\n"
                                    "SET plan_cache_mode = force_generic_plan;\n"
                                    "SET statement_timeout = '3000ms';\n"
                                    f"PREPARE bq{pdecl} AS {q_sql};\n"
                                    f"EXPLAIN (ANALYZE, TIMING OFF, SUMMARY ON) EXECUTE bq{args};\n"
                                )
                                r = subprocess.run([psql, "-X", "-q", "-t", "-A", "-h", pgdir, "-U", "postgres", "-d", "postgres"],
                                                   input=stmt, capture_output=True, text=True)
                                if r.returncode != 0:
                                    if "statement timeout" in r.stderr:
                                        timed_out = True
                                        break
                                    raise RuntimeError(f"bench query {ci}:{kind} failed:\n{r.stderr}")
                                if run_i > 0:
                                    for ln in r.stdout.splitlines():
                                        if "Execution Time:" in ln:
                                            ms_list.append(float(ln.split("Execution Time:")[1].strip().split()[0]))
                            times[(ci, kind)] = None if timed_out else statistics.median(ms_list)
                    results[with_stats] = times

                def fmt_ms(v): return "   >3000" if v is None else f"{v:8.2f}"
                print(f"=== {n_issues:,} issues, {n_tenants:,} tenant(s) ===", flush=True)
                print(f"  {'Case':<52} | {'Rule':<6} | {'No stats (EX / set ms)':<24} | {'Stats (EX / set ms)':<24} | >10x?")
                for ci, (lbl, rule, *_rest) in enumerate(BENCH_CASES):
                    ex0, s0 = results[False][(ci, "ex")], results[False][(ci, "set")]
                    ex1, s1 = results[True][(ci, "ex")], results[True][(ci, "set")]
                    flags = []
                    for tag, ex_v, s_v in (("no-stats", ex0, s0), ("stats", ex1, s1)):
                        chosen, other = (ex_v, s_v) if rule == "exists" else (s_v, ex_v)
                        if chosen is None and other is not None and 3000.0 / max(other, 0.001) > 10.0:
                            flags.append(f"{tag} >{3000.0/max(other, 0.001):.0f}x")
                        elif chosen is not None and other is not None and other > 0 and chosen / other > 10.0:
                            flags.append(f"{tag} {chosen/other:.1f}x")
                    fl_s = ", ".join(flags) if flags else "-"
                    print(f"  {lbl:<52} | {rule:<6} | {fmt_ms(ex0)} / {fmt_ms(s0)}      | {fmt_ms(ex1)} / {fmt_ms(s1)}      | {fl_s}", flush=True)
                print(flush=True)
    finally:
        cleanup()

def main():
    if "bench" in sys.argv:
        run_bench()
        return 0
    if "emit" in sys.argv:
        path = sys.argv[sys.argv.index("emit") + 1]
        script, _, _ = build_script()
        with open(path, "w", encoding="utf-8") as f:
            f.write(script)
        return 0

    external = bool(os.environ.get("PGHOST") or os.environ.get("PGDATABASE"))
    schema = f"cribble_pg_rel_{os.getpid()}" if external else "cribble_pg_relations"
    script, expected_counts, stats = build_script(schema=schema, cleanup_schema=external)
    res = pg.run_psql(script)
    if res.returncode != 0:
        print("psql failed:", res.returncode, file=sys.stderr)
        if res.stderr:
            print(res.stderr, file=sys.stderr)
        return 1

    version = ""
    wrong = {}
    got_counts = {}
    cat_logs = []
    for line in res.stdout.splitlines():
        if line.startswith("version:"):
            version = line.split(":", 1)[1]
        elif line.startswith("count:"):
            _, sec, val = line.split(":")
            got_counts[sec] = int(val)
        elif line.startswith("catlog:"):
            cat_logs.append(line.split(":", 1)[1])
        elif line.startswith("wrong:"):
            sec = line.split(":", 2)[1]
            wrong.setdefault(sec, []).append(line)
        elif line.strip():
            wrong.setdefault("unexpected", []).append(line)

    count_mismatch = [(sec, want, got_counts.get(sec)) for sec, want in expected_counts.items()
                      if got_counts.get(sec) != want]

    total, kept, forms, hits = stats["rel"]
    stmts, parents_total, empty_parents = stats["lat"]
    walks, thr_checks, steps, max_joins = stats["thr"]
    rel_w = len(wrong.get("rel", []))
    lat_w = len(wrong.get("lat1", [])) + len(wrong.get("lat2", []))
    thr_w = len(wrong.get("thr", [])) + len(wrong.get("thrat", []))
    cat_w = len(wrong.get("cat", []))

    print(f"Postgres {version}")
    print(f"relations: {got_counts.get('rel', 0)} filters over 100 small worlds, up to 3 hops, {kept} rows kept; wrong: {rel_w}")
    print("  each row of the rule was printed:", ", ".join(f"{k} {v}" for k, v in sorted(forms.items())))
    print("  tests of each link:", ", ".join(f"{k} {v}" for k, v in sorted(hits.items())))
    print(f"lateral pages: {got_counts.get('lat', 0)} statements across {parents_total} parents ({empty_parents} empty), both ways and from tokens; wrong: {lat_w}")
    print(f"order and selection through references: {walks} lists ({got_counts.get('thr', 0)} queries), {steps} steps in sort keys, at most {max_joins} joins; wrong: {thr_w}")
    print(f"pg_constraint checks: {got_counts.get('cat', 0)} transitions; wrong: {cat_w}")
    for cl in cat_logs:
        print(" ", cl)

    if count_mismatch:
        print("COUNT MISMATCH:", count_mismatch, file=sys.stderr)
    for k, vs in wrong.items():
        for w in vs[:3]:
            print(" ", w)

    total_wrong = sum(len(v) for v in wrong.values()) + len(count_mismatch)
    return 1 if total_wrong else 0

if __name__ == "__main__":
    sys.exit(main())
