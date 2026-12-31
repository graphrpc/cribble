#!/usr/bin/env python3
"""The SQL for Postgres against a separate three-valued evaluator, on random filters, pages, sets of keys and index plans.

    python3 -I postgres.py                 runs against a private Postgres cluster (or PGHOST if set)
    python3 -I postgres.py emit out.sql    writes the psql script to out.sql without running it
    python3 -I postgres.py bench           measures lookup timings and planner estimates on 100,000 rows

Imports the evaluator, row generator and random filter generator from diff.py. Every operand is written as a typed literal,
matching the parameter types that cribble binds. Each flag puts one error back, which this test must see as wrong rows:
  --bare-eq, --no-collation, --octet-ends-with, --bare-ends-with, --locale-lower, --not-any-null,
  --flags-any-eq, --round-instant, --round-decimal, --check-range-only, --array-any-null,
  --array-length, --one-way, --no-nulls-after, --engine-nulls, --bad-key-pair, --raw-nul,
  --fold-first, --row-value-always, --two-in-keys."""
import functools, math, os, random, re, shutil, signal, statistics, subprocess, sys, tempfile

sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))
import diff as d
from diff import A, N, NOT, OPS, TEXTS, cmp, ev, formula, join, low, ordered, rows

FLAGS = (
    "bare-eq", "no-collation", "octet-ends-with", "bare-ends-with", "locale-lower",
    "not-any-null", "flags-any-eq", "round-instant", "round-decimal", "check-range-only",
    "array-any-null", "array-length", "one-way", "no-nulls-after", "engine-nulls",
    "bad-key-pair", "raw-nul", "fold-first", "row-value-always", "two-in-keys",
)
(
    BARE_EQ, NO_COLLATION, OCTET_ENDS, BARE_ENDS, LOCALE_LOWER,
    NOT_ANY_NULL, FLAGS_ANY_EQ, ROUND_INSTANT, ROUND_DECIMAL, CHECK_RANGE_ONLY,
    ARRAY_ANY_NULL, ARRAY_LENGTH, ONE_WAY, NO_NULLS_AFTER, ENGINE_NULLS,
    BAD_KEY_PAIR, RAW_NUL, FOLD_FIRST, ROW_ALWAYS, TWO_IN_KEYS,
) = ("--" + f in sys.argv for f in FLAGS)

# Exact PostgreSQL timestamptz bounds in microseconds since 1970-01-01T00:00:00Z:
#   4714-11-24 00:00:00.000000+00 BC  to  294276-12-31 23:59:59.999999+00
MIN_TS_US = -210_866_803_200_000_000
MAX_TS_US = 9_224_318_015_999_999_999
MIN_TS_NS = MIN_TS_US * 1000
MAX_TS_NS = MAX_TS_US * 1000

STEP = {"t": 1000, "d": 100}
ENDS = {
    "n": (-2**63, 2**63 - 1),
    "v": (-2**63, 2**63 - 1),
    "id": (-2**63, 2**63 - 1),
    "t": (MIN_TS_NS, MAX_TS_NS),
    "d": (-9999 * 100, 9999 * 100),
}
TEXT_COLS = {"s", "u", "s_c", "s_ci", "u_c", "u_ci"}
NUL_FREE_TEXTS = [s for s in TEXTS if "\0" not in s]

# ------------------------------------------------------------------------------------------------ typed SQL literals
def pg_str(s):
    """Encode a NUL-free Python str as a pure-ASCII Postgres E'...' literal."""
    assert "\0" not in s, "NUL byte must never be bound on Postgres"
    out = []
    for ch in s:
        o = ord(ch)
        if ch == "\\":
            out.append("\\\\")
        elif ch == "'":
            out.append("''")
        elif 0x20 <= o <= 0x7E:
            out.append(ch)
        elif o <= 0xFFFF:
            out.append(f"\\u{o:04x}")
        else:
            out.append(f"\\U{o:08x}")
    return "E'" + "".join(out) + "'"

def arr_quote(s):
    assert "\0" not in s, "NUL byte must never be bound on Postgres"
    return '"' + s.replace("\\", "\\\\").replace('"', '\\"') + '"'

def fmt_ts(us):
    assert MIN_TS_US <= us <= MAX_TS_US, f"timestamp out of Postgres range: {us}"
    days, rem = divmod(us, 86_400_000_000)
    sec, frac = divmod(rem, 1_000_000)
    hh, rem = divmod(sec, 3600)
    mm, ss = divmod(rem, 60)
    z = days + 719468
    era = z // 146097
    doe = z - era * 146097
    yoe = (doe - doe // 1460 + doe // 36524 - doe // 146096) // 365
    y = yoe + era * 400
    doy = doe - (365 * yoe + yoe // 4 - yoe // 100)
    mp = (5 * doy + 2) // 153
    dd = doy - (153 * mp + 2) // 5 + 1
    mo = mp + 3 if mp < 10 else mp - 9
    if mo <= 2:
        y += 1
    bc = ""
    if y <= 0:
        y = 1 - y
        bc = " BC"
    frac_s = f".{frac:06d}" if frac else ""
    return f"{y:04d}-{mo:02d}-{dd:02d} {hh:02d}:{mm:02d}:{ss:02d}{frac_s}+00{bc}"

def fmt_dec(coeff, scale):
    if scale == 0:
        return str(coeff)
    sign = "-" if coeff < 0 else ""
    s = str(abs(coeff)).rjust(scale + 1, "0")
    return f"{sign}{s[:-scale]}.{s[-scale:]}"

def fmt_f64(v):
    if math.isnan(v):
        return "NaN"
    if math.isinf(v):
        return "-Infinity" if v < 0 else "Infinity"
    if v == 0.0:
        return "-0.0" if math.copysign(1.0, v) < 0 else "0.0"
    return repr(v)

def lit_int8(v): return f"'{int(v)}'::int8"
def lit_text(v): return f"{pg_str(v)}::text"
def lit_ts(ns): return f"'{fmt_ts(ns // 1000)}'::timestamptz"
def lit_dec_d(v): return f"'{fmt_dec(v // 100, 2)}'::numeric"
def lit_num(coeff, scale): return f"'{fmt_dec(coeff, scale)}'::numeric"
def lit_bytea(v): return f"'\\x{v.hex()}'::bytea"
def lit_f64(v): return f"'{fmt_f64(v)}'::float8"

def lit_val(m, v):
    if m in TEXT_COLS: return lit_text(v)
    if m == "t": return lit_ts(v)
    if m == "d": return lit_dec_d(v)
    return lit_int8(v)

def lit_array_raw(pg_type, items, fmt_elem):
    body = "{" + ",".join("NULL" if x is None else fmt_elem(x) for x in items) + "}"
    return f"{pg_str(body)}::{pg_type}[]"

def lit_array(m, vs):
    if m in TEXT_COLS: return lit_array_raw("text", vs, arr_quote)
    if m == "t": return lit_array_raw("timestamptz", vs, lambda x: arr_quote(fmt_ts(x // 1000)))
    if m == "d": return lit_array_raw("numeric", vs, lambda x: fmt_dec(x // 100, 2))
    return lit_array_raw("int8", vs, lambda x: str(int(x)))

# ------------------------------------------------------------------------------------------------ operand fitting and SQL printer
def fit(m, v, ends=ENDS, step=STEP):
    if m in TEXT_COLS:
        if "\0" in v:
            return "between", v.split("\0", 1)[0]
        return "exact", v
    if m not in ends:
        return "exact", v
    (lo, hi), st = ends[m], step.get(m, 1)
    if v > hi: return "above", None
    if v < lo: return "below", None
    if v % st == 0: return "exact", v
    if (m == "t" and ROUND_INSTANT) or (m == "d" and ROUND_DECIMAL):
        # Planted error: round to nearest storable step instead of rewriting.
        q, r = divmod(v, st)
        w = (q + (1 if r * 2 >= st else 0)) * st
        w = max(lo, min(hi, w))
        return "exact", w
    return "between", (v // st) * st

def folded(always, neg, there):
    if not FOLD_FIRST: return there if always != neg else N
    return (there.replace("IS NOT NULL", "IS NULL") if neg else there) if always else (A if neg else N)

def bound(m, op, v, ends=ENDS, step=STEP):
    how, w = fit(m, v, ends, step)
    if how == "between":
        if m in TEXT_COLS and RAW_NUL:
            # Planted error: use the cut operand with the original operator (e.g. x < b).
            return (N if op == "=" else op), w
        return ("<=" if op[0] == "<" else ">") if op != "=" else N, w
    if how == "exact":
        return op, w
    return (N if op == "=" or (how == "above") != (op[0] == "<") else A), None

def col_expr(x, m, op, bare_eq=False):
    if m not in TEXT_COLS:
        return x
    if op in ("=", "<>"):
        return x if bare_eq else f'{x} COLLATE "C"'
    return x if NO_COLLATION else f'{x} COLLATE "C"'

def tests(x, m, bounds, neg, there, lit=None, ends=ENDS, step=STEP, bare_eq=False, already_c=False):
    got = [bound(m, *b, ends=ends, step=step) for b in bounds]
    if any(b[0] == N for b in got): return folded(False, neg, there)
    got = [b for b in got if b[0] != A]
    if not got: return folded(True, neg, there)
    fmt = lit or (lambda v: lit_val(m, v))
    parts = []
    for op, v in got:
        eff = NOT[op] if neg else op
        lhs = x if already_c else col_expr(x, m, eff, bare_eq=bare_eq)
        parts.append(f"{lhs} {eff} {fmt(v)}")
    return join("OR" if neg else "AND", parts)

def sql(f, neg=False, t='"lv0"', depth=0, text_col="s", bare_eq=False):
    k = f[0]
    if k == "not": return sql(f[1], not neg, t, depth, text_col=text_col, bare_eq=bare_eq)
    if k in ("and", "or"):
        return join("AND" if (k == "and") != neg else "OR",
                    [sql(x, neg, t, depth, text_col=text_col, bare_eq=bare_eq) for x in f[1]])
    if k in ("any", "all", "count"):
        lv = f'"lv{depth + 1}"'
        there = f'{t}."has_l" IS NOT NULL'
        of = f'FROM "c" AS {lv} WHERE {lv}."fk" = {t}."id"'
        if k == "count":
            return join("AND", [there, f"(SELECT count(*) {of}) {NOT[f[1]] if neg else f[1]} {lit_int8(f[2])}"])
        p = sql(f[1], False, lv, depth + 1, text_col="u", bare_eq=bare_eq)
        if k == "any":
            q = N if p == N else f"EXISTS (SELECT 1 {of}" + ("" if p == A else f" AND ({p})") + ")"
        else:
            q = A if p == A else f"NOT EXISTS (SELECT 1 {of}" + ("" if p == N else f" AND ({p}) IS NOT TRUE") + ")"
        if q in (A, N): return there if (q == A) != neg else N
        if neg: q = q[4:] if q.startswith("NOT ") else "NOT " + q
        return join("AND", [there, q])
    if k == "null":
        col = "c_a" if f[1] == "c" else (text_col if f[1] == "s" else f[1])
        return f'{t}."{col}" IS {"NOT " if neg else ""}NULL'
    if k in ("ceq", "cin"):
        a, b = f'{t}."c_a"', f'{t}."c_b"'
        if k == "cin" and not f[1]: return A if neg else N
        def one(v):
            if not neg:
                return join("AND", [f"{a} = {lit_int8(v[0])}",
                                    f"{b} IS NULL" if v[1] is None else f"{b} = {lit_int8(v[1])}"])
            return join("OR", [f"{a} <> {lit_int8(v[0])}",
                               f"{b} IS NOT NULL" if v[1] is None else f"({b} <> {lit_int8(v[1])} OR {b} IS NULL)"])
        xs = [one(v) for v in ([f[1]] if k == "ceq" else f[1])]
        return join("AND", [f"{a} IS NOT NULL"] + xs) if neg else join("OR", xs)
    if k in ("overlaps", "encloses", "inside"):
        s, e = f'{t}."r_s"', f'{t}."r_e"'
        a, b = f[1]
        q = lambda c, op, v: f"{c} {NOT[op] if neg else op} {lit_int8(v)}"
        both, either = ("OR", "AND") if neg else ("AND", "OR")
        if k == "inside":
            xs = [q(s, ">=", a), q(e, "<=", a)] if a == b else [q(s, ">=", a), q(s, "<", b), q(e, "<=", b)]
        elif k == "encloses" and a != b:
            xs = [q(s, "<=", a), q(e, ">=", b)]
        else:
            xs = [q(s, "<=", a) if a == b else q(s, "<", b), join(either, [q(e, ">", a), q(s, ">=", a)])]
        return join(both, xs)

    m, y = f[1], f[2]
    col = text_col if m == "s" else m
    x = f'{t}."{col}"'
    there = f"{x} IS NOT NULL"
    if k == "cmp":
        return tests(x, col, [(f[3], y)], neg, there, bare_eq=bare_eq)
    ci = len(f) > 3 and f[3]
    already_c = False
    if ci:
        if LOCALE_LOWER:
            x = f"lower({x})"
        else:
            x = f'lower({x} COLLATE "C")'
            already_c = True
        y = [low(i) for i in y] if k == "in" else low(y)
    if k == "in":
        if not y: return A if neg else N
        got = [w for h, w in (fit(col, v) for v in y) if h == "exact"]
        if not got: return folded(False, neg, there)
        lhs = x if (already_c or col not in TEXT_COLS or bare_eq) else f'{x} COLLATE "C"'
        if NOT_ANY_NULL and neg:
            return f"NOT ({lhs} = ANY({lit_array(col, got + [None])}))"
        return f"{lhs} {'<> ALL' if neg else '= ANY'}({lit_array(col, got)})"
    if k == "starts":
        if not y: return folded(True, neg, there)
        if "\0" in y: return folded(False, neg, there)
        end = d.after(y)
        return tests(x, col, [(">=", y)] + ([("<", end)] if end else []), neg, there, already_c=already_c)
    if k == "ends":
        if not y: return folded(True, neg, there)
        if "\0" in y: return folded(False, neg, there)
        p = lit_text(y)
        len_fn = "octet_length" if OCTET_ENDS else "char_length"
        arg = x if (already_c or BARE_ENDS) else f'{x} COLLATE "C"'
        return f"right({arg}, {len_fn}({p})) {'<>' if neg else '='} {p}"
    if k == "has":
        if not y: return folded(True, neg, there)
        if "\0" in y: return folded(False, neg, there)
        arg = x if already_c else f'{x} COLLATE "C"'
        return f"strpos({arg}, {lit_text(y)}) {'=' if neg else '>'} 0"
    if not y: return folded(k == "bits_all", neg, there)
    if k == "bits_all" or FLAGS_ANY_EQ:
        return f"({x} & {lit_int8(y)}) {'<>' if neg else '='} {lit_int8(y)}"
    return f"({x} & {lit_int8(y)}) {'=' if neg else '<>'} '0'::int8"

def where_clause(w):
    return "" if w == A else " WHERE " + ("false" if w == N else w)

def statement(f, text_col="s", bare_eq=False):
    w = sql(f, text_col=text_col, bare_eq=bare_eq)
    return 'SELECT "lv0"."id" FROM "t" AS "lv0"' + where_clause(w)

# ------------------------------------------------------------------------------------------------ order and seek
def seek(keys, at, never):
    x = lambda m: f'"lv0"."{m}"'
    there = lambda m: A if m in never else f"{x(m)} IS NOT NULL"
    fits = [None if at[m] is None else fit(m, at[m]) for m, _, _ in keys]
    if (all(m in never for m, _, _ in keys)
            and len({dd for _, dd, _ in keys}) == 1
            and (ROW_ALWAYS and all(f[1] is not None for f in fits) or all(f[0] == "exact" for f in fits))):
        lhs = ", ".join(x(m) + (' COLLATE "C"' if m == "s" and not NO_COLLATION else "") for m, _, _ in keys)
        rhs = ", ".join(lit_val(m, w) for (m, _, _), (_, w) in zip(keys, fits))
        return f"({lhs}) {'<' if keys[0][1] else '>'} ({rhs})"
    out = N
    for m, desc, first in reversed(keys):
        v = at[m]
        if v is None:
            later, tie = (there(m) if first else N), f"{x(m)} IS NULL"
        else:
            op = "<" if desc and not (ONE_WAY and m == keys[0][0]) else ">"
            later = tests(x(m), m, [(op, v)], False, there(m))
            if m not in never and not first and not NO_NULLS_AFTER:
                later = join("OR", [later, f"{x(m)} IS NULL"])
            tie = tests(x(m), m, [("=", v)], False, there(m))
        out = join("OR", [later, join("AND", [tie, out])])
    m, desc, first = keys[0]
    if at[m] is not None and (first or m in never):
        out = join("AND", [tests(x(m), m, [("<=" if desc else ">=", at[m])], False, there(m)), out])
    return out

def order_by(keys, never):
    def part(m, desc, first):
        c = f'"lv0"."{m}"' + (' COLLATE "C"' if m == "s" and not NO_COLLATION else "")
        d_s = " DESC" if desc else ""
        # Postgres sorts nulls largest: ASC -> NULLS LAST (first=False), DESC -> NULLS FIRST (first=True).
        n_s = "" if m in never or first == desc or ENGINE_NULLS else (" NULLS FIRST" if first else " NULLS LAST")
        return c + d_s + n_s
    return ", ".join(part(*k) for k in keys)

# ------------------------------------------------------------------------------------------------ check emitter helpers
def emit_id_check(out, seq, tag, query, want_ids, ordered_res=False):
    want = ",".join(str(i) for i in want_ids)
    inner = query if ordered_res else f"{query} ORDER BY \"lv0\".\"id\""
    out.append(
        f"SELECT 'wrong:{tag}|' || _got || '|want:{want}' "
        f"FROM (VALUES (nextval('{seq}'), array_to_string(ARRAY({inner}), ','))) _c(_k, _got) "
        f"WHERE _got <> '{want}';"
    )

def emit_key_check(out, seq, tag, query, want_str):
    out.append(
        f"SELECT 'wrong:{tag}|' || _got || '|want:{want_str}' "
        f"FROM (VALUES (nextval('{seq}'), array_to_string(ARRAY({query}), ','))) _c(_k, _got) "
        f"WHERE _got <> '{want_str}';"
    )

def hex_utf8(s): return s.encode("utf-8").hex()

# ------------------------------------------------------------------------------------------------ additional type and collation checks
def add_text_collation_checks(out, data, counts):
    """Equality, lists, contains, ends_with, ascii_ci across default, C, and nondeterministic ICU columns; NUL ranges; flags precedence."""
    out.append("CREATE TEMP SEQUENCE _n_text;")
    n = 0
    # 1. Equality: both bare `x = $1` and `x COLLATE "C" = $1` on default and C columns;
    #    on s_ci, `x COLLATE "C" = $1` (or bare under --bare-eq, which produces a row too many).
    extra_needles = list(TEXTS) + ["e\u0301", "a\0", "\0a"]
    for needle in extra_needles:
        for neg in (False, True):
            f = ("cmp", "s", needle, "=")
            if neg: f = ("not", f)
            want = [r["id"] for r in data if ev(f, r) is True]
            for col, bare in (("s", True), ("s", False), ("s_c", True), ("s_c", False), ("s_ci", BARE_EQ)):
                q = statement(f, text_col=col, bare_eq=bare)
                emit_id_check(out, "_n_text", f"eq:{col}:{'bare' if bare else 'c'}:{n}", q, want)
                n += 1
        # Both forms together: (x = $1 AND x COLLATE "C" = $1) over all three columns (positive equality).
        f_pos = ("cmp", "s", needle, "=")
        want_pos = [r["id"] for r in data if ev(f_pos, r) is True]
        for col in ("s", "s_c", "s_ci"):
            if "\0" in needle:
                q_both = 'SELECT "lv0"."id" FROM "t" AS "lv0" WHERE false'
            else:
                p = lit_text(needle)
                q_both = f'SELECT "lv0"."id" FROM "t" AS "lv0" WHERE ("lv0"."{col}" = {p} AND "lv0"."{col}" COLLATE "C" = {p})'
            emit_id_check(out, "_n_text", f"eq:{col}:both:{n}", q_both, want_pos)
            n += 1
    # 2. Text lists (= ANY / <> ALL) at lengths 0, 1, 2, 5, 140 across all three columns (including NUL items).
    g = random.Random(20261231)
    for col in ("s", "s_c", "s_ci"):
        for length in (0, 1, 2, 5, 140):
            base = [g.choice(TEXTS) for _ in range(min(length, 5))]
            if length == 140:
                base += [chr(0x4e00 + i) for i in range(135)]
            for neg in (False, True):
                for ci in (False, True):
                    f = ("in", "s", base, ci)
                    if neg: f = ("not", f)
                    want = [r["id"] for r in data if ev(f, r) is True]
                    q = statement(f, text_col=col, bare_eq=(col == "s_ci" and BARE_EQ and not ci))
                    emit_id_check(out, "_n_text", f"tlist:{col}:{length}:{int(neg)}:{int(ci)}:{n}", q, want)
                    n += 1
            # Both forms together for positive = ANY: (x = ANY($1) AND x COLLATE "C" = ANY($1)).
            f_any = ("in", "s", base, False)
            want_any = [r["id"] for r in data if ev(f_any, r) is True]
            ok_items = [v for v in base if "\0" not in v]
            if not ok_items:
                q_any_both = 'SELECT "lv0"."id" FROM "t" AS "lv0" WHERE false'
            else:
                arr = lit_array("s", ok_items)
                q_any_both = f'SELECT "lv0"."id" FROM "t" AS "lv0" WHERE ("lv0"."{col}" = ANY({arr}) AND "lv0"."{col}" COLLATE "C" = ANY({arr}))'
            emit_id_check(out, "_n_text", f"tlist:{col}:both:{length}:{n}", q_any_both, want_any)
            n += 1
    # 3. starts_with, ends_with & contains across all three columns (shorter texts, empty text, multi-byte UTF-8, NUL needles).
    for needle in ("", "a", "A", ".txt", "txt", "x.TXT", "\u00e9", "\u00c9", "\U0010ffff", "a\0b", "\0"):
        for op in ("starts", "ends", "has"):
            for neg in (False, True):
                for ci in (False, True):
                    f = (op, "s", needle, ci)
                    if neg: f = ("not", f)
                    want = [r["id"] for r in data if ev(f, r) is True]
                    for col in ("s", "s_c", "s_ci"):
                        q = statement(f, text_col=col)
                        emit_id_check(out, "_n_text", f"{op}:{col}:{n}", q, want)
                        n += 1
    # Also verify bare right(x, char_length($1)) = $1 on deterministic columns s and s_c.
    for needle in (".txt", "txt", "\u00e9", "\U0010ffff"):
        for neg in (False, True):
            f = ("ends", "s", needle, False)
            if neg: f = ("not", f)
            want = [r["id"] for r in data if ev(f, r) is True]
            p = lit_text(needle)
            len_fn = "octet_length" if OCTET_ENDS else "char_length"
            for col in ("s", "s_c"):
                q = f'SELECT "lv0"."id" FROM "t" AS "lv0" WHERE right("lv0"."{col}", {len_fn}({p})) {"<>" if neg else "="} {p}'
                emit_id_check(out, "_n_text", f"ends_bare:{col}:{n}", q, want)
                n += 1
    # 4. NUL-byte ranges rewritten end by end (lo, hi with NUL in either or both ends).
    nul_ranges = [
        ("\0", "a"), ("\0", "a\0b"), ("a\0", "b"), ("a\0a", "a\0b"), ("a", "a\0b"),
        ("a\0b", "b\0a"), ("", "\0"), ("A\0", "a\0"),
    ]
    for lo, hi in nul_ranges:
        for neg in (False, True):
            f = ("and", [("cmp", "s", lo, ">="), ("cmp", "s", hi, "<")])
            if neg: f = ("not", f)
            want = [r["id"] for r in data if ev(f, r) is True]
            w = tests('"lv0"."s"', "s", [(">=", lo), ("<", hi)], neg, '"lv0"."s" IS NOT NULL')
            q = 'SELECT "lv0"."id" FROM "t" AS "lv0"' + where_clause(w)
            emit_id_check(out, "_n_text", f"nulrange:{n}", q, want)
            n += 1
    # 5. Flags: verify `&` binds tighter than `=` on Postgres (bracketed and unbracketed agree).
    for mask in range(1, 8):
        for kind in ("bits_all", "bits_any"):
            for neg in (False, True):
                f = (kind, "f", mask)
                if neg: f = ("not", f)
                want = [r["id"] for r in data if ev(f, r) is True]
                if kind == "bits_all":
                    q_unbr = f'SELECT "lv0"."id" FROM "t" AS "lv0" WHERE "lv0"."f" & {lit_int8(mask)} {"<>" if neg else "="} {lit_int8(mask)}'
                else:
                    q_unbr = f'SELECT "lv0"."id" FROM "t" AS "lv0" WHERE "lv0"."f" & {lit_int8(mask)} {"=" if neg else "<>"} \'0\'::int8'
                emit_id_check(out, "_n_text", f"flag_prec:{n}", q_unbr, want)
                n += 1
    # 6. strpos on the third column (nondeterministic ICU): works with COLLATE "C" on every version;
    #    without COLLATE "C", refused before PG 18 and case-insensitive (wrong) on PG 18+.
    out.append("""DO $$
DECLARE
    vnum int := current_setting('server_version_num')::int;
    cnt int;
BEGIN
    SELECT count(*) INTO cnt FROM "t" WHERE strpos("s_ci" COLLATE "C", 'a'::text) > 0;
    BEGIN
        EXECUTE 'SELECT count(*) FROM "t" WHERE strpos("s_ci", ''a''::text) > 0' INTO cnt;
        IF vnum < 180000 THEN
            RAISE EXCEPTION 'strpos without COLLATE "C" unexpectedly succeeded on PG %', vnum;
        END IF;
        -- On PG 18+, verify that bare strpos on s_ci matches case-insensitively (unlike COLLATE "C").
        PERFORM 1 WHERE strpos('A'::text COLLATE "ci", 'a'::text COLLATE "ci") > 0;
        IF NOT FOUND THEN
            RAISE EXCEPTION 'strpos on s_ci on PG % did not fold case as expected', vnum;
        END IF;
    EXCEPTION WHEN feature_not_supported THEN
        IF vnum >= 180000 THEN
            RAISE EXCEPTION 'strpos without COLLATE "C" unexpectedly refused on PG %', vnum;
        END IF;
    END;
END $$;""")
    out.append("SELECT 'count:text:' || currval('_n_text');")
    counts["text"] = n

def add_instant_checks(out, counts):
    """Instants: microsecond storage, sub-microsecond nanosecond rewriting, and extremes (4714-11-24 BC and 294276)."""
    ts_rows = [
        (1, None),
        (2, MIN_TS_NS),
        (3, MIN_TS_NS + 1000),
        (4, -2000),
        (5, -1000),
        (6, 0),
        (7, 1000),
        (8, 2000),
        (9, 946_684_800_000_000_000),
        (10, MAX_TS_NS - 1000),
        (11, MAX_TS_NS),
    ]
    out.append('CREATE TABLE "t_ts"("id" int8 PRIMARY KEY, "t" timestamptz);')
    for rid, ns in ts_rows:
        out.append(f'INSERT INTO "t_ts" VALUES ({rid}, {"NULL" if ns is None else lit_ts(ns)});')
    out.append("CREATE TEMP SEQUENCE _n_ts;")
    operands = [
        MIN_TS_NS - 10**18, MIN_TS_NS - 1000, MIN_TS_NS - 1,
        MIN_TS_NS, MIN_TS_NS + 1, MIN_TS_NS + 500, MIN_TS_NS + 999, MIN_TS_NS + 1000,
        -1500, -1001, -1000, -999, -600, -500, -400, -1, 0, 1, 400, 500, 600, 999, 1000, 1001,
        MAX_TS_NS - 1000, MAX_TS_NS - 500, MAX_TS_NS - 1, MAX_TS_NS,
        MAX_TS_NS + 1, MAX_TS_NS + 500, MAX_TS_NS + 1000, MAX_TS_NS + 10**18,
    ]
    n = 0
    for v in operands:
        for op in OPS:
            for neg in (False, True):
                want = []
                for rid, ns in ts_rows:
                    if ns is None: continue
                    res = cmp(op, ns, v)
                    if (not res if neg else res): want.append(rid)
                w = tests('"lv0"."t"', "t", [(op, v)], neg, '"lv0"."t" IS NOT NULL')
                q = 'SELECT "lv0"."id" FROM "t_ts" AS "lv0"' + where_clause(w)
                emit_id_check(out, "_n_ts", f"ts:{n}", q, want)
                n += 1
    # Lists of timestamptz (empty, short, sub-microsecond, out-of-range, 140 elements).
    ts_lists = [
        [],
        [MIN_TS_NS - 1, MAX_TS_NS + 1, 500],
        [MIN_TS_NS, 0, MAX_TS_NS, 500, MIN_TS_NS - 1],
        [-1000, 0, 1000] + [i * 1000 for i in range(10, 150)],
    ]
    for lst in ts_lists:
        for neg in (False, True):
            want = []
            for rid, ns in ts_rows:
                if not lst:
                    if neg: want.append(rid)
                elif ns is not None:
                    res = ns in lst
                    if (not res if neg else res): want.append(rid)
            if not lst:
                w = A if neg else N
            else:
                got = [w_ for h, w_ in (fit("t", x) for x in lst) if h == "exact"]
                if not got:
                    w = folded(False, neg, '"lv0"."t" IS NOT NULL')
                elif NOT_ANY_NULL and neg:
                    w = f'NOT ("lv0"."t" = ANY({lit_array("t", got + [None])}))'
                else:
                    w = f'"lv0"."t" {"<> ALL" if neg else "= ANY"}({lit_array("t", got)})'
            q = 'SELECT "lv0"."id" FROM "t_ts" AS "lv0"' + where_clause(w)
            emit_id_check(out, "_n_ts", f"ts_list:{n}", q, want)
            n += 1
    out.append("SELECT 'count:ts:' || currval('_n_ts');")
    counts["ts"] = n

def add_numeric_and_check_tests(out, counts):
    """Wide integers (u64, i65, u256), decimals (decimal(20,8)), and CHECK constraints on range + min_scale."""
    u64_max = 2**64 - 1
    i65_min, i65_max = -(2**64), 2**64 - 1
    u256_max = 2**256 - 1
    dec20_8_max = 10**20 - 1  # scaled by 10^8 -> 999999999999.99999999

    ms_u64 = "" if CHECK_RANGE_ONLY else ' AND min_scale("u64") = 0'
    ms_i65 = "" if CHECK_RANGE_ONLY else ' AND min_scale("i65") = 0'
    ms_u256 = "" if CHECK_RANGE_ONLY else ' AND min_scale("u256") = 0'
    ms_dec = "" if CHECK_RANGE_ONLY else ' AND min_scale("dec") <= 8'

    out.append(f'''CREATE TABLE "t_num"(
    "id" int8 PRIMARY KEY,
    "u64" numeric CONSTRAINT "cribble u64 u64" CHECK ("u64" >= 0 AND "u64" <= {u64_max}{ms_u64}),
    "i65" numeric CONSTRAINT "cribble i65 i65" CHECK ("i65" >= {i65_min} AND "i65" <= {i65_max}{ms_i65}),
    "u256" numeric CONSTRAINT "cribble u256 u256" CHECK ("u256" >= 0 AND "u256" <= {u256_max}{ms_u256}),
    "dec" numeric CONSTRAINT "cribble dec decimal(20,8)" CHECK ("dec" >= -{fmt_dec(dec20_8_max, 8)} AND "dec" <= {fmt_dec(dec20_8_max, 8)}{ms_dec})
);''')

    # 1. CHECK acceptance/rejection tests (values in range go in; beyond range, finer scale, NaN/Inf do not).
    out.append("CREATE TEMP SEQUENCE _n_check;")
    check_cases = [
        # (col, literal_sql, should_accept)
        ("u64", "NULL", True),
        ("u64", "'0'::numeric", True),
        ("u64", "'0.000'::numeric", True),
        ("u64", "'1.00'::numeric", True),
        ("u64", f"'{u64_max}'::numeric", True),
        ("u64", "'-1'::numeric", False),
        ("u64", f"'{u64_max + 1}'::numeric", False),
        ("u64", "'0.5'::numeric", False),
        ("u64", "'1.00000001'::numeric", False),
        ("u64", "'NaN'::numeric", False),
        ("u64", "'Infinity'::numeric", False),
        ("u64", "'-Infinity'::numeric", False),
        ("i65", "NULL", True),
        ("i65", f"'{i65_min}'::numeric", True),
        ("i65", "'-1'::numeric", True),
        ("i65", "'0'::numeric", True),
        ("i65", f"'{i65_max}'::numeric", True),
        ("i65", f"'{i65_min - 1}'::numeric", False),
        ("i65", f"'{i65_max + 1}'::numeric", False),
        ("i65", "'-0.5'::numeric", False),
        ("u256", "'0'::numeric", True),
        ("u256", f"'{u256_max}'::numeric", True),
        ("u256", "'-1'::numeric", False),
        ("u256", f"'{u256_max + 1}'::numeric", False),
        ("u256", "'0.0001'::numeric", False),
        ("dec", "NULL", True),
        ("dec", "'0'::numeric", True),
        ("dec", "'1.0'::numeric", True),
        ("dec", "'1.0000000000'::numeric", True),
        ("dec", "'64250.5'::numeric", True),
        ("dec", "'-0.00000001'::numeric", True),
        ("dec", f"'-{fmt_dec(dec20_8_max, 8)}'::numeric", True),
        ("dec", f"'{fmt_dec(dec20_8_max, 8)}'::numeric", True),
        ("dec", "'1000000000000'::numeric", False),
        ("dec", "'-1000000000000'::numeric", False),
        ("dec", "'0.000000001'::numeric", False),
        ("dec", "'-0.000000001'::numeric", False),
        ("dec", "'64250.500000005'::numeric", False),
        ("dec", "'NaN'::numeric", False),
        ("dec", "'Infinity'::numeric", False),
        ("dec", "'-Infinity'::numeric", False),
    ]
    out.append('CREATE TEMP TABLE _check_wrong(msg text);')
    lines = ["DO $$", "DECLARE ok boolean;", "BEGIN"]
    for idx, (col, val_sql, want_ok) in enumerate(check_cases):
        lines.append("  PERFORM nextval('_n_check');")
        lines.append("  BEGIN")
        lines.append(f'    INSERT INTO "t_num"("id", "{col}") VALUES ({10000 + idx}, {val_sql});')
        lines.append(f'    DELETE FROM "t_num" WHERE "id" = {10000 + idx};')
        lines.append("    ok := true;")
        lines.append("  EXCEPTION WHEN check_violation THEN")
        lines.append("    ok := false;")
        lines.append("  END;")
        lines.append(f"  IF ok <> {'true' if want_ok else 'false'} THEN")
        lines.append(f"    INSERT INTO _check_wrong VALUES ('wrong:check:{idx}:{col}:' || ok::text || '|want:{str(want_ok).lower()}');")
        lines.append("  END IF;")
    lines.append("END $$;")
    out.append("\n".join(lines))
    out.append("SELECT msg FROM _check_wrong;")
    out.append("SELECT 'count:check:' || currval('_n_check');")
    counts["check"] = len(check_cases)

    # 2. Populate t_num and test wide integers & decimals filters + lists (exact, beside, finer than scale, beyond width).
    # Represent all values at scale 10 (coeff * 10^-10) for exact integer comparison in Python!
    S = 10**10
    S8 = 10**2  # 10^-8 in scale-10 units
    num_rows = [
        (1, None, None, None, None),
        (2, 0, i65_min, 0, -dec20_8_max * S8),
        (3, 1, -1, 1, -1 * S8),
        (4, 2**63, 0, 2**128, 0),
        (5, u64_max - 1, 1, u256_max - 1, 1 * S8),
        (6, u64_max, i65_max, u256_max, 6425050000000 * S8),
        (7, 100, 100, 10**38, dec20_8_max * S8),
    ]
    for rid, u64v, i65v, u256v, decv in num_rows:
        out.append(
            f'INSERT INTO "t_num" VALUES ({rid}, '
            f'{"NULL" if u64v is None else lit_num(u64v, 0)}, '
            f'{"NULL" if i65v is None else lit_num(i65v, 0)}, '
            f'{"NULL" if u256v is None else lit_num(u256v, 0)}, '
            f'{"NULL" if decv is None else lit_num(decv // S8, 8)});'
        )
    out.append("CREATE TEMP SEQUENCE _n_num;")
    col_specs = [
        ("u64", (0, u64_max * S), S, 0,
         [-S, -1, 0, 1, S // 2, S, S + 1, 100 * S, (2**63) * S - 1, (2**63) * S, (2**63) * S + 1,
          u64_max * S - S // 2, u64_max * S, u64_max * S + 1, (u64_max + 1) * S]),
        ("i65", (i65_min * S, i65_max * S), S, 0,
         [(i65_min - 1) * S, i65_min * S - 1, i65_min * S, i65_min * S + S // 2,
          -S - 1, -S, -S // 2, -1, 0, 1, S // 2, S, i65_max * S, i65_max * S + 1, (i65_max + 1) * S]),
        ("u256", (0, u256_max * S), S, 0,
         [-S, -1, 0, S // 2, S, (2**128) * S - S // 2, (2**128) * S, (2**128) * S + S // 2,
          (10**38) * S, u256_max * S - 1, u256_max * S, u256_max * S + 1, (u256_max + 1) * S]),
        ("dec", (-dec20_8_max * S8, dec20_8_max * S8), S8, 8,
         [-(dec20_8_max + 1) * S8, -dec20_8_max * S8 - 1, -dec20_8_max * S8, -dec20_8_max * S8 + 50,
          -S8 - 50, -S8, -50, -1, 0, 1, 50, 60, S8, S8 + 1,
          6425050000000 * S8 - 50, 6425050000000 * S8, 6425050000000 * S8 + 50,
          dec20_8_max * S8, dec20_8_max * S8 + 1, (dec20_8_max + 1) * S8]),
    ]
    # Note: in fit(), use m="d" when ROUND_DECIMAL should trigger!
    n = 0
    for col, col_ends, col_step, col_scale, ops_vals in col_specs:
        row_vals = {
            "u64": [(r[0], None if r[1] is None else r[1] * S) for r in num_rows],
            "i65": [(r[0], None if r[2] is None else r[2] * S) for r in num_rows],
            "u256": [(r[0], None if r[3] is None else r[3] * S) for r in num_rows],
            "dec": [(r[0], r[4]) for r in num_rows],
        }[col]
        ends_map = {"d": col_ends}
        step_map = {"d": col_step}
        fmt = lambda v, cs=col_step, sc=col_scale: lit_num(v // cs, sc)
        for v in ops_vals:
            for op in OPS:
                for neg in (False, True):
                    want = [rid for rid, rv in row_vals if rv is not None and (not cmp(op, rv, v) if neg else cmp(op, rv, v))]
                    w = tests(f'"lv0"."{col}"', "d", [(op, v)], neg, f'"lv0"."{col}" IS NOT NULL',
                              lit=fmt, ends=ends_map, step=step_map)
                    q = 'SELECT "lv0"."id" FROM "t_num" AS "lv0"' + where_clause(w)
                    emit_id_check(out, "_n_num", f"num:{col}:{n}", q, want)
                    n += 1
        # Numeric lists (= ANY / <> ALL) including 1.0 vs 1.00 and finer/out-of-range operands.
        for lst in ([], [ops_vals[0], ops_vals[3]], [0, S, ops_vals[4], ops_vals[-1]]):
            for neg in (False, True):
                if not lst:
                    want = [rid for rid, _ in row_vals] if neg else []
                    w = A if neg else N
                else:
                    want = [rid for rid, rv in row_vals if rv is not None and ((rv not in lst) if neg else (rv in lst))]
                    got = [w_ for h, w_ in (fit("d", x, ends_map, step_map) for x in lst) if h == "exact"]
                    if not got:
                        w = folded(False, neg, f'"lv0"."{col}" IS NOT NULL')
                    else:
                        arr = lit_array_raw("numeric", got + ([None] if NOT_ANY_NULL and neg else []),
                                            lambda x, cs=col_step, sc=col_scale: fmt_dec(x // cs, sc))
                        if NOT_ANY_NULL and neg:
                            w = f'NOT ("lv0"."{col}" = ANY({arr}))'
                        else:
                            w = f'"lv0"."{col}" {"<> ALL" if neg else "= ANY"}({arr})'
                q = 'SELECT "lv0"."id" FROM "t_num" AS "lv0"' + where_clause(w)
                emit_id_check(out, "_n_num", f"numlist:{col}:{n}", q, want)
                n += 1
    # Explicit 1.0 = 1.00 numeric equality check.
    emit_id_check(out, "_n_num", f"num_scale_eq:{n}",
                  'SELECT "lv0"."id" FROM "t_num" AS "lv0" WHERE "lv0"."u64" = \'1.00\'::numeric', [3])
    n += 1
    out.append("SELECT 'count:num:' || currval('_n_num');")
    counts["num"] = n

def after_bytes(p):
    b = bytearray(p)
    while b:
        c = b.pop()
        if c < 0xFF:
            b.append(c + 1)
            return bytes(b)
    return None

def add_bytea_checks(out, counts):
    """bytea: equality, lists, range, order, starts_with as a range."""
    bvals = [None, b"", b"\x00", b"\x00\x00", b"\x00\x01", b"\x01", b"a", b"a\x00b", b"ab",
             b"\x7f", b"\x80", b"\xfe", b"\xff", b"\xff\x00", b"\xff\xff", b"a\xff"]
    brows = [(i + 1, v) for i, v in enumerate(bvals)]
    out.append('CREATE TABLE "t_bytes"("id" int8 PRIMARY KEY, "b" bytea);')
    for rid, v in brows:
        out.append(f'INSERT INTO "t_bytes" VALUES ({rid}, {"NULL" if v is None else lit_bytea(v)});')
    out.append("CREATE TEMP SEQUENCE _n_bytes;")
    n = 0
    non_null = [v for v in bvals if v is not None]
    # Equality & order
    for v in non_null:
        for op in OPS:
            for neg in (False, True):
                want = [rid for rid, bv in brows if bv is not None and (not cmp(op, bv, v) if neg else cmp(op, bv, v))]
                eff = NOT[op] if neg else op
                q = f'SELECT "lv0"."id" FROM "t_bytes" AS "lv0" WHERE "lv0"."b" {eff} {lit_bytea(v)}'
                emit_id_check(out, "_n_bytes", f"bytea_cmp:{n}", q, want)
                n += 1
    # Ranges
    for lo, hi in ((b"", b"\x01"), (b"\x00", b"\x01"), (b"a", b"b"), (b"\x7f", b"\x80"), (b"\xfe", b"\xff\x00")):
        for neg in (False, True):
            want = [rid for rid, bv in brows if bv is not None and (not (lo <= bv < hi) if neg else (lo <= bv < hi))]
            if neg:
                w = f'("lv0"."b" < {lit_bytea(lo)} OR "lv0"."b" >= {lit_bytea(hi)})'
            else:
                w = f'("lv0"."b" >= {lit_bytea(lo)} AND "lv0"."b" < {lit_bytea(hi)})'
            q = f'SELECT "lv0"."id" FROM "t_bytes" AS "lv0" WHERE {w}'
            emit_id_check(out, "_n_bytes", f"bytea_rng:{n}", q, want)
            n += 1
    # starts_with as a range
    for p in (b"", b"\x00", b"\x00\x00", b"a", b"a\x00", b"a\xff", b"\xff", b"\xff\xff"):
        for neg in (False, True):
            want = [rid for rid, bv in brows if bv is not None and (not bv.startswith(p) if neg else bv.startswith(p))]
            if not p:
                w = folded(True, neg, '"lv0"."b" IS NOT NULL')
            else:
                end = after_bytes(p)
                bs = [(">=", p)] + ([("<", end)] if end is not None else [])
                w = join("OR" if neg else "AND", [f'"lv0"."b" {NOT[op] if neg else op} {lit_bytea(val)}' for op, val in bs])
            q = 'SELECT "lv0"."id" FROM "t_bytes" AS "lv0"' + where_clause(w)
            emit_id_check(out, "_n_bytes", f"bytea_sw:{n}", q, want)
            n += 1
    # Lists (lengths 0, 1, 3, 140)
    b_lists = [[], [b""], [b"\x00", b"a\x00b", b"\xff"], non_null + [bytes([i & 0xFF, i >> 8]) for i in range(130)]]
    for lst in b_lists:
        for neg in (False, True):
            if not lst:
                want = [rid for rid, _ in brows] if neg else []
                w = A if neg else N
            else:
                want = [rid for rid, bv in brows if bv is not None and ((bv not in lst) if neg else (bv in lst))]
                arr = lit_array_raw("bytea", lst + ([None] if NOT_ANY_NULL and neg else []), lambda x: arr_quote("\\x" + x.hex()))
                w = f'NOT ("lv0"."b" = ANY({arr}))' if (NOT_ANY_NULL and neg) else f'"lv0"."b" {"<> ALL" if neg else "= ANY"}({arr})'
            q = 'SELECT "lv0"."id" FROM "t_bytes" AS "lv0"' + where_clause(w)
            emit_id_check(out, "_n_bytes", f"bytea_list:{n}", q, want)
            n += 1
    # ORDER BY bytea (all 4 combinations of ASC/DESC x NULLS FIRST/LAST)
    for desc in (False, True):
        for first in (False, True):
            ks = [("b", desc, first), ("id", desc, True)]
            want = [rid for rid, _ in sorted(brows, key=functools.cmp_to_key(
                lambda a, b: ordered({"b": a[1], "id": a[0]}, {"b": b[1], "id": b[0]}, ks)))]
            q = f'SELECT "lv0"."id" FROM "t_bytes" AS "lv0" ORDER BY {order_by(ks, {"id"})}'
            emit_id_check(out, "_n_bytes", f"bytea_ord:{n}", q, want, ordered_res=True)
            n += 1
    out.append("SELECT 'count:bytes:' || currval('_n_bytes');")
    counts["bytes"] = n

def fkey(v):
    return (1, 0.0) if math.isnan(v) else (0, 0.0 if v == 0.0 else v)

def add_float_checks(out, counts):
    """float8: -0.0, NaN, both infinities, by filter and by order (-0.0 = 0.0, NaN = NaN, NaN > +inf)."""
    fvals = [None, float("-inf"), -1e308, -1.5, -1e-308, -0.0, 0.0, 1e-308, 1.5, 1e308, float("inf"), float("nan")]
    frows = [(i + 1, v) for i, v in enumerate(fvals)]
    out.append('CREATE TABLE "t_flt"("id" int8 PRIMARY KEY, "fl" float8);')
    for rid, v in frows:
        out.append(f'INSERT INTO "t_flt" VALUES ({rid}, {"NULL" if v is None else lit_f64(v)});')
    out.append("CREATE TEMP SEQUENCE _n_flt;")
    n = 0
    non_null = [v for v in fvals if v is not None]
    # Filters: <, <=, >, >=, =
    for v in non_null:
        kv = fkey(v)
        for op in OPS:
            for neg in (False, True):
                want = [rid for rid, fv in frows if fv is not None and (not cmp(op, fkey(fv), kv) if neg else cmp(op, fkey(fv), kv))]
                eff = NOT[op] if neg else op
                q = f'SELECT "lv0"."id" FROM "t_flt" AS "lv0" WHERE "lv0"."fl" {eff} {lit_f64(v)}'
                emit_id_check(out, "_n_flt", f"flt_cmp:{n}", q, want)
                n += 1
    # Lists: = ANY / <> ALL with -0.0, 0.0, NaN, +/-inf
    for lst in ([], [-0.0], [float("nan")], [float("-inf"), 0.0, float("inf"), float("nan")]):
        klst = {fkey(x) for x in lst}
        for neg in (False, True):
            if not lst:
                want = [rid for rid, _ in frows] if neg else []
                w = A if neg else N
            else:
                want = [rid for rid, fv in frows if fv is not None and ((fkey(fv) not in klst) if neg else (fkey(fv) in klst))]
                arr = lit_array_raw("float8", lst + ([None] if NOT_ANY_NULL and neg else []), fmt_f64)
                w = f'NOT ("lv0"."fl" = ANY({arr}))' if (NOT_ANY_NULL and neg) else f'"lv0"."fl" {"<> ALL" if neg else "= ANY"}({arr})'
            q = 'SELECT "lv0"."id" FROM "t_flt" AS "lv0"' + where_clause(w)
            emit_id_check(out, "_n_flt", f"flt_list:{n}", q, want)
            n += 1
    # ORDER BY and seek on float8 (including -0.0, 0.0, NaN, +/-inf, NULL)
    def flt_ord(a, b, desc, first):
        ax, bx = a[1], b[1]
        if (ax is None) != (bx is None):
            return -1 if (ax is None) == first else 1
        if ax is not None and fkey(ax) != fkey(bx):
            return -1 if (fkey(ax) < fkey(bx)) != desc else 1
        if a[0] == b[0]: return 0
        return -1 if (a[0] < b[0]) != desc else 1
    for desc in (False, True):
        for first in (False, True):
            want = [rid for rid, _ in sorted(frows, key=functools.cmp_to_key(lambda a, b: flt_ord(a, b, desc, first)))]
            ks = [("fl", desc, first), ("id", desc, True)]
            q = f'SELECT "lv0"."id" FROM "t_flt" AS "lv0" ORDER BY {order_by(ks, {"id"})}'
            emit_id_check(out, "_n_flt", f"flt_ord:{n}", q, want, ordered_res=True)
            n += 1
            for at_id, at_fl in ((1, None), (2, float("-inf")), (6, -0.0), (7, 0.0), (11, float("inf")), (12, float("nan"))):
                want_s = [rid for rid, fv in sorted(frows, key=functools.cmp_to_key(lambda a, b: flt_ord(a, b, desc, first)))
                          if flt_ord((rid, fv), (at_id, at_fl), desc, first) > 0]
                if at_fl is None:
                    later = '"lv0"."fl" IS NOT NULL' if first else N
                    tie = '"lv0"."fl" IS NULL'
                else:
                    op_l = "<" if desc else ">"
                    later = f'"lv0"."fl" {op_l} {lit_f64(at_fl)}'
                    if not first: later = join("OR", [later, '"lv0"."fl" IS NULL'])
                    tie = f'"lv0"."fl" = {lit_f64(at_fl)}'
                id_after = f'"lv0"."id" {"<" if desc else ">"} {lit_int8(at_id)}'
                w = join("OR", [later, join("AND", [tie, id_after])])
                if at_fl is not None and first:
                    w = join("AND", [f'"lv0"."fl" {"<=" if desc else ">="} {lit_f64(at_fl)}', w])
                q = f'SELECT "lv0"."id" FROM "t_flt" AS "lv0"' + where_clause(w) + f' ORDER BY {order_by(ks, {"id"})}'
                emit_id_check(out, "_n_flt", f"flt_seek:{n}", q, want_s, ordered_res=True)
                n += 1
    out.append("SELECT 'count:flt:' || currval('_n_flt');")
    counts["flt"] = n

def add_array_collection_checks(out, counts):
    """Array collections: unnest(x), cardinality(x), null elements, null array, empty array."""
    arr_rows = [
        (1, None, None),
        (2, [], []),
        (3, [None], [None]),
        (4, [None, None], [None, None]),
        (5, [1, None], ["a", None]),
        (6, [1, 2], ["a", "A"]),
        (7, [0, 1, 2], ["", "a", "b"]),
        (8, [2, None, 2], ["\u00c9", None, "\u00e9"]),
        (9, [None, 0], [None, "a.txt"]),
    ]
    out.append('CREATE TABLE "t_arr"("id" int8 PRIMARY KEY, "vn" int8[], "vs" text[]);')
    for rid, vn, vs in arr_rows:
        out.append(
            f'INSERT INTO "t_arr" VALUES ({rid}, '
            f'{"NULL" if vn is None else lit_array_raw("int8", vn, lambda x: str(x))}, '
            f'{"NULL" if vs is None else lit_array_raw("text", vs, arr_quote)});'
        )
    out.append("CREATE TEMP SEQUENCE _n_arr;")
    n = 0

    def ev_arr(kind, col_key, pred, neg):
        out_ids = []
        for rid, vn, vs in arr_rows:
            arr = vn if col_key == "vn" else vs
            if kind == "null":
                res = arr is None
            elif arr is None:
                res = None
            elif kind == "count":
                op, k = pred
                res = cmp(op, len(arr), k)
            else:
                vals = [pred(x) is True for x in arr]
                res = any(vals) if kind == "any" else all(vals)
            if neg and res is not None:
                res = not res
            if res is True:
                out_ids.append(rid)
        return out_ids

    # is_null / is_present
    for col in ("vn", "vs"):
        for neg in (False, True):
            want = ev_arr("null", col, None, neg)
            q = f'SELECT "lv0"."id" FROM "t_arr" AS "lv0" WHERE "lv0"."{col}" IS {"NOT " if neg else ""}NULL'
            emit_id_check(out, "_n_arr", f"arr_null:{n}", q, want)
            n += 1
    # count via cardinality (planted: array_length(x, 1) returns NULL on empty array!)
    for col in ("vn", "vs"):
        for op in OPS:
            for k in (0, 1, 2, 3):
                for neg in (False, True):
                    want = ev_arr("count", col, (op, k), neg)
                    eff = NOT[op] if neg else op
                    cnt_fn = f'array_length("lv0"."{col}", 1)' if ARRAY_LENGTH else f'cardinality("lv0"."{col}")'
                    q = f'SELECT "lv0"."id" FROM "t_arr" AS "lv0" WHERE {cnt_fn} {eff} {lit_int8(k)}'
                    emit_id_check(out, "_n_arr", f"arr_cnt:{n}", q, want)
                    n += 1
    # any / none / all / not all over int8[]
    int_preds = [
        ("eq", lambda v: lambda x: None if x is None else x == v, lambda v: f'"lv1"."v" = {lit_int8(v)}', 1),
        ("eq2", lambda v: lambda x: None if x is None else x == v, lambda v: f'"lv1"."v" = {lit_int8(v)}', 2),
        ("eq9", lambda v: lambda x: None if x is None else x == v, lambda v: f'"lv1"."v" = {lit_int8(v)}', 9),
        ("gt0", lambda _: lambda x: None if x is None else x > 0, lambda _: '"lv1"."v" > \'0\'::int8', None),
        ("isnull", lambda _: lambda x: x is None, lambda _: '"lv1"."v" IS NULL', None),
    ]
    for pname, mk_ev, mk_sql, eq_val in int_preds:
        for kind in ("any", "all"):
            for neg in (False, True):
                want = ev_arr(kind, "vn", mk_ev(eq_val), neg)
                there = '"lv0"."vn" IS NOT NULL'
                if ARRAY_ANY_NULL and kind == "any" and eq_val is not None:
                    # Planted error: `= ANY(arr)` on a nullable-element array turns `NOT (k = ANY(arr))` into NULL!
                    core = f'NOT ({lit_int8(eq_val)} = ANY("lv0"."vn"))' if neg else f'{lit_int8(eq_val)} = ANY("lv0"."vn")'
                    w = f"{there} AND {core}"
                elif kind == "any":
                    ex = f'EXISTS (SELECT 1 FROM unnest("lv0"."vn") AS "lv1"("v") WHERE ({mk_sql(eq_val)}))'
                    w = f"{there} AND {'NOT ' if neg else ''}{ex}"
                else:
                    ex = f'EXISTS (SELECT 1 FROM unnest("lv0"."vn") AS "lv1"("v") WHERE ({mk_sql(eq_val)}) IS NOT TRUE)'
                    w = f"{there} AND {'' if neg else 'NOT '}{ex}"
                q = f'SELECT "lv0"."id" FROM "t_arr" AS "lv0" WHERE {w}'
                emit_id_check(out, "_n_arr", f"arr_n:{pname}:{kind}:{int(neg)}:{n}", q, want)
                n += 1
    # any / none / all / not all over text[] (with COLLATE "C", ascii_ci, NUL operand)
    text_preds = [
        ("eq_a", lambda x: None if x is None else x == "a", '"lv1"."u" COLLATE "C" = \'a\'::text'),
        ("ci_a", lambda x: None if x is None else low(x) == "a", 'lower("lv1"."u" COLLATE "C") = \'a\'::text'),
        ("ci_E", lambda x: None if x is None else low(x) == "\u00c9", f'lower("lv1"."u" COLLATE "C") = {lit_text("\u00c9")}'),
        ("gt_A", lambda x: None if x is None else x > "A", '"lv1"."u" COLLATE "C" > \'A\'::text'),
        ("ends", lambda x: None if x is None else x.endswith(".txt"), 'right("lv1"."u" COLLATE "C", char_length(\'.txt\'::text)) = \'.txt\'::text'),
        ("nul_lt", lambda x: None if x is None else x < "a\0b", '"lv1"."u" COLLATE "C" <= \'a\'::text'),
    ]
    for pname, ev_fn, p_sql in text_preds:
        for kind in ("any", "all"):
            for neg in (False, True):
                want = ev_arr(kind, "vs", ev_fn, neg)
                there = '"lv0"."vs" IS NOT NULL'
                if kind == "any":
                    ex = f'EXISTS (SELECT 1 FROM unnest("lv0"."vs") AS "lv1"("u") WHERE ({p_sql}))'
                    w = f"{there} AND {'NOT ' if neg else ''}{ex}"
                else:
                    ex = f'EXISTS (SELECT 1 FROM unnest("lv0"."vs") AS "lv1"("u") WHERE ({p_sql}) IS NOT TRUE)'
                    w = f"{there} AND {'' if neg else 'NOT '}{ex}"
                q = f'SELECT "lv0"."id" FROM "t_arr" AS "lv0" WHERE {w}'
                emit_id_check(out, "_n_arr", f"arr_s:{pname}:{kind}:{int(neg)}:{n}", q, want)
                n += 1
    # always / never over arrays (including is_empty = none(always) on NULL, [], [NULL])
    for pname, ev_fn, p_sql in (("always", lambda x: True, A), ("never", lambda x: False, N)):
        for kind in ("any", "all"):
            for neg in (False, True):
                want = ev_arr(kind, "vn", ev_fn, neg)
                there = '"lv0"."vn" IS NOT NULL'
                if kind == "any":
                    q_core = N if p_sql == N else 'EXISTS (SELECT 1 FROM unnest("lv0"."vn") AS "lv1"("v"))'
                else:
                    q_core = A if p_sql == A else 'NOT EXISTS (SELECT 1 FROM unnest("lv0"."vn") AS "lv1"("v"))'
                if q_core in (A, N):
                    w = there if (q_core == A) != neg else N
                else:
                    if neg: q_core = q_core[4:] if q_core.startswith("NOT ") else "NOT " + q_core
                    w = f"{there} AND {q_core}"
                q = 'SELECT "lv0"."id" FROM "t_arr" AS "lv0"' + where_clause(w)
                emit_id_check(out, "_n_arr", f"arr_const:{pname}:{kind}:{int(neg)}:{n}", q, want)
                n += 1
    out.append("SELECT 'count:arr:' || currval('_n_arr');")
    counts["arr"] = n

# ------------------------------------------------------------------------------------------------ index plan matrix
PLAN_CASES = [
    # (name, table_idx_kind, prep_types, sql_template, mode)
    # mode: "cond_s" (Index Cond mentions s), "order" (no Sort node), "cond_both" (Index Cond mentions a AND s)
    ("eq bare",          "sa", "(text)",        'SELECT a FROM {tbl} WHERE s = $1', "cond_s"),
    ("eq col C",         "sa", "(text)",        'SELECT a FROM {tbl} WHERE s COLLATE "C" = $1', "cond_s"),
    ("eq op C",          "sa", "(text)",        'SELECT a FROM {tbl} WHERE s = $1 COLLATE "C"', "cond_s"),
    ("eq both",          "sa", "(text)",        'SELECT a FROM {tbl} WHERE (s = $1 AND s COLLATE "C" = $1)', "cond_s"),
    ("gt bare",          "sa", "(text)",        'SELECT a FROM {tbl} WHERE s > $1', "cond_s"),
    ("gt col C",         "sa", "(text)",        'SELECT a FROM {tbl} WHERE s COLLATE "C" > $1', "cond_s"),
    ("gt op C",          "sa", "(text)",        'SELECT a FROM {tbl} WHERE s > $1 COLLATE "C"', "cond_s"),
    ("range bare",       "sa", "(text, text)",  'SELECT a FROM {tbl} WHERE s >= $1 AND s < $2', "cond_s"),
    ("range col C",      "sa", "(text, text)",  'SELECT a FROM {tbl} WHERE s COLLATE "C" >= $1 AND s COLLATE "C" < $2', "cond_s"),
    ("range op C",       "sa", "(text, text)",  'SELECT a FROM {tbl} WHERE s >= $1 COLLATE "C" AND s < $2 COLLATE "C"', "cond_s"),
    ("any bare",         "sa", "(text[])",      'SELECT a FROM {tbl} WHERE s = ANY($1)', "cond_s"),
    ("any col C",        "sa", "(text[])",      'SELECT a FROM {tbl} WHERE s COLLATE "C" = ANY($1)', "cond_s"),
    ("any both",         "sa", "(text[])",      'SELECT a FROM {tbl} WHERE (s = ANY($1) AND s COLLATE "C" = ANY($1))', "cond_s"),
    ("rowval bare",      "sa", "(text, int8)",  'SELECT a FROM {tbl} WHERE (s, a) > ($1, $2)', "cond_s"),
    ("rowval col C",     "sa", "(text, int8)",  'SELECT a FROM {tbl} WHERE (s COLLATE "C", a) > ($1, $2)', "cond_s"),
    ("rowval op C",      "sa", "(text, int8)",  'SELECT a FROM {tbl} WHERE (s, a) > ($1 COLLATE "C", $2)', "cond_s"),
    ("order bare",       "sa", "()",            'SELECT a FROM {tbl} ORDER BY s, a LIMIT 10', "order"),
    ("order col C",      "sa", "()",            'SELECT a FROM {tbl} ORDER BY s COLLATE "C", a LIMIT 10', "order"),
    ("unnest bare",      "as", "(int8[], text[])", 'SELECT a, s FROM {tbl} WHERE (a, s) IN (SELECT * FROM unnest($1, $2))', "cond_both"),
    ("unnest col C",     "as", "(int8[], text[])", 'SELECT a, s FROM {tbl} WHERE (a, s COLLATE "C") IN (SELECT * FROM unnest($1, $2))', "cond_both"),
    ("exists col C (a,s)", "as", "(int8[], text[])", 'SELECT a, s FROM {tbl} WHERE EXISTS (SELECT 1 FROM unnest($1, $2) AS u(k0, k1) WHERE {tbl}.a = u.k0 AND {tbl}.s COLLATE "C" = u.k1)', "cond_both"),
    ("exists both (a,s)",  "as", "(int8[], text[])", 'SELECT a, s FROM {tbl} WHERE EXISTS (SELECT 1 FROM unnest($1, $2) AS u(k0, k1) WHERE {tbl}.a = u.k0 AND {tbl}.s = u.k1 AND {tbl}.s COLLATE "C" = u.k1)', "cond_both"),
    ("exists col C (s,a)", "sa", "(int8[], text[])", 'SELECT a, s FROM {tbl} WHERE EXISTS (SELECT 1 FROM unnest($1, $2) AS u(k0, k1) WHERE {tbl}.a = u.k0 AND {tbl}.s COLLATE "C" = u.k1)', "cond_both"),
    ("exists both (s,a)",  "sa", "(int8[], text[])", 'SELECT a, s FROM {tbl} WHERE EXISTS (SELECT 1 FROM unnest($1, $2) AS u(k0, k1) WHERE {tbl}.a = u.k0 AND {tbl}.s = u.k1 AND {tbl}.s COLLATE "C" = u.k1)', "cond_both"),
]

PLAN_TABLES = [
    ("cc", 'text COLLATE "C"', '(s, a)',                    '(a, s)'),
    ("cd", 'text COLLATE "C"', '(s COLLATE "default", a)',  '(a, s COLLATE "default")'),
    ("dc", 'text',             '(s COLLATE "C", a)',        '(a, s COLLATE "C")'),
    ("dd", 'text',             '(s, a)',                    '(a, s)'),
]

# Expected index usability across all four (column, index) collation pairs.
# A COLLATE "C" column with a "default" index contradicts its own column, so every spelling is no there.
def plan_expected(case_name, tbl_key):
    col_c = tbl_key[0] == "c"
    idx_c = tbl_key[1] == "c"
    if "both" in case_name:
        return not (col_c and not idx_c)
    if "bare" in case_name:
        return col_c == idx_c
    return idx_c

def add_index_plan_probes(out):
    """Build tables/indexes and emit EXPLAIN (COSTS OFF) under forced generic plan with seq/bitmap scans off."""
    for key, col_type, idx_sa, idx_as in PLAN_TABLES:
        out.append(f'CREATE TABLE "ip_{key}_sa"("s" {col_type} NOT NULL, "a" int8 NOT NULL);')
        out.append(f'CREATE TABLE "ip_{key}_as"("a" int8 NOT NULL, "s" {col_type} NOT NULL);')
        out.append(f'INSERT INTO "ip_{key}_sa" SELECT \'k\' || to_char(i, \'FM00000\'), i FROM generate_series(1, 2000) i;')
        out.append(f'INSERT INTO "ip_{key}_as" SELECT i, \'k\' || to_char(i, \'FM00000\') FROM generate_series(1, 2000) i;')
        out.append(f'CREATE INDEX "ip_{key}_i_sa" ON "ip_{key}_sa" {idx_sa};')
        out.append(f'CREATE INDEX "ip_{key}_i_as" ON "ip_{key}_as" {idx_as};')
        out.append(f'ANALYZE "ip_{key}_sa", "ip_{key}_as";')
    out.append("SET enable_seqscan = off;")
    out.append("SET enable_bitmapscan = off;")
    out.append("SET plan_cache_mode = force_generic_plan;")
    exec_args = {
        "(text)": "('k00001'::text)",
        "(text, text)": "('k00001'::text, 'k00010'::text)",
        "(text[])": "('{\"k00001\",\"k00002\"}'::text[])",
        "(text, int8)": "('k00001'::text, '1'::int8)",
        "()": "",
        "(int8[], text[])": "('{1,2}'::int8[], '{\"k00001\",\"k00002\"}'::text[])",
    }
    for ci, (cname, idx_kind, ptypes, tmpl, _mode) in enumerate(PLAN_CASES):
        for key, _, _, _ in PLAN_TABLES:
            tbl = f'"ip_{key}_{idx_kind}"'
            pname = f"ip_p_{ci}_{key}"
            body = tmpl.format(tbl=tbl)
            p_decl = "" if ptypes == "()" else ptypes
            out.append(f"PREPARE {pname}{p_decl} AS {body};")
            out.append(f"SELECT 'plan_begin:{ci}:{key}';")
            out.append(f"EXPLAIN (COSTS OFF) EXECUTE {pname}{exec_args[ptypes]};")
            out.append(f"SELECT 'plan_end:{ci}:{key}';")
    out.append("RESET plan_cache_mode;")
    out.append("RESET enable_bitmapscan;")
    out.append("RESET enable_seqscan;")

def eval_index_plan(mode, plan_lines):
    text = "\n".join(plan_lines)
    if mode == "order":
        return ("Index Scan" in text or "Index Only Scan" in text) and "Sort" not in text
    ic_lines = [ln for ln in plan_lines if "Index Cond:" in ln]
    if not ic_lines:
        return False
    ic = " ".join(ic_lines)
    if mode == "cond_s":
        return bool(re.search(r"\bs\b", ic))
    if mode == "cond_both":
        return bool(re.search(r"\ba\b", ic) and re.search(r"\bs\b", ic))
    raise ValueError(mode)

# ------------------------------------------------------------------------------------------------ build full psql script
def build_script(schema="cribble_pg_filters", cleanup_schema=False):
    g = random.Random(20261223)
    data = rows(g, 90, nul=False)
    out = [
        r"\set ON_ERROR_STOP on",
        "SET client_min_messages = warning;",
        "SET synchronous_commit = off;",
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
        'CREATE TABLE "t"("id" int8 PRIMARY KEY, "s" text, "s_c" text COLLATE "C", "s_ci" text COLLATE "ci", '
        '"n" int8, "f" int8, "t" timestamptz, "d" numeric, "c_a" int8, "c_b" int8, '
        '"r_s" int8 NOT NULL, "r_e" int8 NOT NULL, "has_l" int8);',
        'CREATE TABLE "c"("fk" int8 NOT NULL, "v" int8, "u" text);',
        'CREATE INDEX c_fk ON "c"("fk");',
    ]
    for r in data:
        s_lit = "NULL" if r["s"] is None else lit_text(r["s"])
        n_lit = "NULL" if r["n"] is None else lit_int8(r["n"])
        f_lit = "NULL" if r["f"] is None else lit_int8(r["f"])
        t_lit = "NULL" if r["t"] is None else lit_ts(r["t"])
        d_lit = "NULL" if r["d"] is None else lit_dec_d(r["d"])
        ca, cb = r["c"] or (None, None)
        ca_lit = "NULL" if ca is None else lit_int8(ca)
        cb_lit = "NULL" if cb is None else lit_int8(cb)
        hl_lit = "NULL" if r["l"] is None else "'1'::int8"
        out.append(
            f'INSERT INTO "t" VALUES ({lit_int8(r["id"])}, {s_lit}, {s_lit}, {s_lit}, '
            f'{n_lit}, {f_lit}, {t_lit}, {d_lit}, {ca_lit}, {cb_lit}, '
            f'{lit_int8(r["r"][0])}, {lit_int8(r["r"][1])}, {hl_lit});'
        )
        for e in r["l"] or []:
            v_lit = "NULL" if e["v"] is None else lit_int8(e["v"])
            u_lit = "NULL" if e["u"] is None else lit_text(e["u"])
            out.append(f'INSERT INTO "c" VALUES ({lit_int8(r["id"])}, {v_lit}, {u_lit});')
    out.append('CREATE TABLE "k" AS SELECT "id", "s", "n", "t" FROM "t" WHERE "s" IS NOT NULL AND "n" IS NOT NULL AND "t" IS NOT NULL;')

    counts = {}
    stats = {}

    # 1. 60,000 random filters (imported from diff.py)
    out.append("BEGIN;")
    out.append("CREATE TEMP SEQUENCE _n_filter;")
    kept = unknown = whole = 0
    for i in range(60_000):
        f = formula(g, 3)
        text = statement(f)
        says = {r["id"]: ev(f, r) for r in data}
        want = [r["id"] for r in data if says[r["id"]] is True]
        kept += len(want)
        unknown += sum(x is None for x in says.values())
        whole += text.endswith(" false") or "WHERE" not in text
        emit_id_check(out, "_n_filter", f"filter:{i}", text, want)
    out.append("SELECT 'count:filter:' || currval('_n_filter');")
    out.append("COMMIT;")
    counts["filter"] = 60_000
    stats["filter"] = (len(data), kept, unknown, whole)

    # 2. 6,000 walks of pages (12,000 seeks, both ways, all 4 NullOrder settings + mixed)
    out.append("BEGIN;")
    out.append("CREATE TEMP SEQUENCE _n_seek;")
    solid = [r for r in data if r["s"] is not None and r["n"] is not None and r["t"] is not None]
    steps = by_row = 0
    null_modes = ("smallest", "largest", "first", "last", "mixed")
    for i in range(6_000):
        tight = g.random() < 0.5
        table, some, never = ("k", solid, {"id", "s", "n", "t"}) if tight else ("t", data, {"id"})
        ms = g.sample(["s", "n", "t"] if tight else ["s", "n", "t", "d"], g.randrange(0, 3))
        one = g.random() < 0.5
        d0 = g.random() < 0.5
        mode = null_modes[i % len(null_modes)]
        keys = []
        for m in ms:
            desc = d0 if one else g.random() < 0.5
            if mode == "smallest": first = not desc
            elif mode == "largest": first = desc
            elif mode == "first": first = True
            elif mode == "last": first = False
            else: first = g.random() < 0.5
            keys.append((m, desc, first))
        keys.append(("id", keys[-1][1] if keys else d0, True))
        for ks in (keys, [(m, not dd, not nf) for m, dd, nf in keys]):
            at = {m: g.choice(some)[m] for m, _, _ in ks}
            if at.get("t") is not None and g.random() < 0.5:
                at["t"] += g.choice([1, 500, -1, 500_000])
            if "t" in at and g.random() < 0.05:
                at["t"] = g.choice([MIN_TS_NS - 1, MAX_TS_NS + 1])
            if "n" in at and g.random() < 0.3:
                at["n"] = g.choice([2**70, -2**70])
            if "s" in at and g.random() < 0.15:
                at["s"] = g.choice(["a\0b", "\0"])
            w = seek(ks, at, never)
            by_row += w.startswith("(") and (") < (" in w or ") > (" in w)
            text = f'SELECT "lv0"."id" FROM "{table}" AS "lv0"' + where_clause(w) + " ORDER BY " + order_by(ks, never)
            want = [r["id"] for r in sorted(some, key=functools.cmp_to_key(lambda a, b: ordered(a, b, ks)))
                    if ordered(r, at, ks) > 0]
            emit_id_check(out, "_n_seek", f"seek:{steps}", text, want, ordered_res=True)
            steps += 1
    out.append("SELECT 'count:seek:' || currval('_n_seek');")
    out.append("COMMIT;")
    counts["seek"] = steps
    stats["seek"] = (steps, by_row)

    # 3. 2,000 sets of keys across all three collations (default, C, ci), 1-part and 2-part via unnest
    words_all = list(NUL_FREE_TEXTS)
    words_ci = []
    seen_cf = set()
    for w_ in NUL_FREE_TEXTS:
        cf = w_.casefold()
        if cf not in seen_cf:
            seen_cf.add(cf)
            words_ci.append(w_)
    key_specs = [
        ("def", "text", words_all),
        ("c",   'text COLLATE "C"', words_all),
        ("ci",  'text COLLATE "ci"', words_ci),
    ]
    for sfx, ctype, ws in key_specs:
        out.append(f'CREATE TABLE "one_{sfx}"("code" {ctype} PRIMARY KEY);')
        out.append(f'CREATE TABLE "two_{sfx}"("a" int8 NOT NULL, "code" {ctype} NOT NULL, PRIMARY KEY ("a", "code"));')
        for w_ in ws:
            out.append(f'INSERT INTO "one_{sfx}" VALUES ({lit_text(w_)});')
        for a in range(3):
            for w_ in ws[a:]:
                out.append(f'INSERT INTO "two_{sfx}" VALUES ({lit_int8(a)}, {lit_text(w_)});')
    out.append("BEGIN;")
    out.append("CREATE TEMP SEQUENCE _n_keys;")
    sets = 0
    for i in range(2_000):
        asked = [g.choice(TEXTS) for _ in range(g.randrange(0, 8))]
        pairs = [(g.randrange(4), v) for v in asked]
        asked_ok = [v for v in asked if "\0" not in v]
        pairs_ok = [(a, v) for a, v in pairs if "\0" not in v]
        for sfx, _, ws in key_specs:
            # One-part text key: single COLLATE "C" and both forms (bare AND COLLATE "C")
            want1 = sorted(set(asked) & set(ws))
            want1_s = ",".join(hex_utf8(x) for x in want1)
            if not asked_ok:
                q1 = f'SELECT encode(convert_to("lv0"."code", \'UTF8\'), \'hex\') FROM "one_{sfx}" AS "lv0" WHERE false'
                q1b = q1
            else:
                arr1 = lit_array("s", asked_ok)
                lhs1 = '"lv0"."code"' if (sfx == "ci" and BARE_EQ) else '"lv0"."code" COLLATE "C"'
                q1 = (f'SELECT encode(convert_to("lv0"."code", \'UTF8\'), \'hex\') FROM "one_{sfx}" AS "lv0" '
                      f'WHERE {lhs1} = ANY({arr1}) ORDER BY "lv0"."code" COLLATE "C"')
                q1b = (f'SELECT encode(convert_to("lv0"."code", \'UTF8\'), \'hex\') FROM "one_{sfx}" AS "lv0" '
                       f'WHERE ("lv0"."code" = ANY({arr1}) AND "lv0"."code" COLLATE "C" = ANY({arr1})) '
                       f'ORDER BY "lv0"."code" COLLATE "C"')
            emit_key_check(out, "_n_keys", f"keys1:{sfx}:{i}", q1, want1_s)
            sets += 1
            emit_key_check(out, "_n_keys", f"keys1:{sfx}:both:{i}", q1b, want1_s)
            sets += 1
            # Two-part (int8, text) key via one EXISTS over one unnest: COLLATE "C" alone and both forms
            want2 = sorted({(a, v) for a, v in pairs if a < 3 and v in ws[a:]})
            want2_s = ",".join(f"{a}:{hex_utf8(v)}" for a, v in want2)
            if not pairs_ok:
                q2 = f'SELECT "lv0"."a"::text || \':\' || encode(convert_to("lv0"."code", \'UTF8\'), \'hex\') FROM "two_{sfx}" AS "lv0" WHERE false'
                q2b = q2
            elif BAD_KEY_PAIR:
                # Planted error: match the two arrays independently (wrong pairing).
                a_arr = lit_array("n", [a for a, _ in pairs_ok])
                s_arr = lit_array("s", [v for _, v in pairs_ok])
                q2 = (f'SELECT "lv0"."a"::text || \':\' || encode(convert_to("lv0"."code", \'UTF8\'), \'hex\') FROM "two_{sfx}" AS "lv0" '
                      f'WHERE "lv0"."a" = ANY({a_arr}) AND "lv0"."code" COLLATE "C" = ANY({s_arr}) '
                      f'ORDER BY "lv0"."a", "lv0"."code" COLLATE "C"')
                q2b = q2
            else:
                a_arr = lit_array("n", [a for a, _ in pairs_ok])
                s_arr = lit_array("s", [v for _, v in pairs_ok])
                cmp_c = '"lv0"."code" = "lv1"."k1"' if (sfx == "ci" and BARE_EQ) else '"lv0"."code" COLLATE "C" = "lv1"."k1"'
                q2 = (f'SELECT "lv0"."a"::text || \':\' || encode(convert_to("lv0"."code", \'UTF8\'), \'hex\') FROM "two_{sfx}" AS "lv0" '
                      f'WHERE EXISTS (SELECT 1 FROM unnest({a_arr}, {s_arr}) AS "lv1"("k0", "k1") '
                      f'WHERE "lv0"."a" = "lv1"."k0" AND {cmp_c}) '
                      f'ORDER BY "lv0"."a", "lv0"."code" COLLATE "C"')
                if TWO_IN_KEYS:
                    q2b = (f'SELECT "lv0"."a"::text || \':\' || encode(convert_to("lv0"."code", \'UTF8\'), \'hex\') FROM "two_{sfx}" AS "lv0" '
                           f'WHERE (("lv0"."a", "lv0"."code") IN (SELECT * FROM unnest({a_arr}, {s_arr})) '
                           f'AND ("lv0"."a", "lv0"."code" COLLATE "C") IN (SELECT * FROM unnest({a_arr}, {s_arr}))) '
                           f'ORDER BY "lv0"."a", "lv0"."code" COLLATE "C"')
                else:
                    q2b = (f'SELECT "lv0"."a"::text || \':\' || encode(convert_to("lv0"."code", \'UTF8\'), \'hex\') FROM "two_{sfx}" AS "lv0" '
                           f'WHERE EXISTS (SELECT 1 FROM unnest({a_arr}, {s_arr}) AS "lv1"("k0", "k1") '
                           f'WHERE "lv0"."a" = "lv1"."k0" AND "lv0"."code" = "lv1"."k1" AND "lv0"."code" COLLATE "C" = "lv1"."k1") '
                           f'ORDER BY "lv0"."a", "lv0"."code" COLLATE "C"')
            emit_key_check(out, "_n_keys", f"keys2:{sfx}:{i}", q2, want2_s)
            sets += 1
            emit_key_check(out, "_n_keys", f"keys2:{sfx}:both:{i}", q2b, want2_s)
            sets += 1
    # Named 1-row regression case over a nondeterministic column with case-variant pairs in the input array.
    out.append('CREATE TABLE "one_row_ci"("a" int8 NOT NULL, "code" text NOT NULL COLLATE "ci", PRIMARY KEY ("a", "code"));')
    out.append('INSERT INTO "one_row_ci" VALUES (\'2\'::int8, E\'ab\'::text);')
    q_one_c = (
        'SELECT "lv0"."a"::text || \':\' || encode(convert_to("lv0"."code", \'UTF8\'), \'hex\') FROM "one_row_ci" AS "lv0" '
        'WHERE EXISTS (SELECT 1 FROM unnest(\'{2,2}\'::int8[], E\'{"ab","aB"}\'::text[]) AS "lv1"("k0", "k1") '
        'WHERE "lv0"."a" = "lv1"."k0" AND "lv0"."code" COLLATE "C" = "lv1"."k1")'
    )
    if TWO_IN_KEYS:
        q_one_b = (
            'SELECT "lv0"."a"::text || \':\' || encode(convert_to("lv0"."code", \'UTF8\'), \'hex\') FROM "one_row_ci" AS "lv0" '
            'WHERE (("lv0"."a", "lv0"."code") IN (SELECT * FROM unnest(\'{2,2}\'::int8[], E\'{"ab","aB"}\'::text[])) '
            'AND ("lv0"."a", "lv0"."code" COLLATE "C") IN (SELECT * FROM unnest(\'{2,2}\'::int8[], E\'{"ab","aB"}\'::text[])))'
        )
    else:
        q_one_b = (
            'SELECT "lv0"."a"::text || \':\' || encode(convert_to("lv0"."code", \'UTF8\'), \'hex\') FROM "one_row_ci" AS "lv0" '
            'WHERE EXISTS (SELECT 1 FROM unnest(\'{2,2}\'::int8[], E\'{"ab","aB"}\'::text[]) AS "lv1"("k0", "k1") '
            'WHERE "lv0"."a" = "lv1"."k0" AND "lv0"."code" = "lv1"."k1" AND "lv0"."code" COLLATE "C" = "lv1"."k1")'
        )
    emit_key_check(out, "_n_keys", "keys2:one_row_ci:c", q_one_c, f"2:{hex_utf8('ab')}")
    emit_key_check(out, "_n_keys", "keys2:one_row_ci:both", q_one_b, f"2:{hex_utf8('ab')}")
    sets += 2
    out.append(
        'SELECT \'two_in_ci_rows:\' || count(*) FROM "one_row_ci" AS "lv0" '
        'WHERE (("lv0"."a", "lv0"."code") IN (SELECT * FROM unnest(\'{2,2}\'::int8[], E\'{"ab","aB"}\'::text[])) '
        'AND ("lv0"."a", "lv0"."code" COLLATE "C") IN (SELECT * FROM unnest(\'{2,2}\'::int8[], E\'{"ab","aB"}\'::text[])));'
    )
    out.append("SELECT 'count:keys:' || currval('_n_keys');")
    out.append("COMMIT;")
    counts["keys"] = sets
    stats["keys"] = sets

    # 4. Additional type and collation checks: text collations, instants, numeric/checks, bytea, float8, arrays
    add_text_collation_checks(out, data, counts)
    add_instant_checks(out, counts)
    add_numeric_and_check_tests(out, counts)
    add_bytea_checks(out, counts)
    add_float_checks(out, counts)
    add_array_collection_checks(out, counts)

    # 5. Index plan table (EXPLAIN under forced generic plan)
    add_index_plan_probes(out)

    if cleanup_schema:
        out.append(f"DROP SCHEMA {schema} CASCADE;")

    script = "\n".join(out) + "\n"
    assert "\0" not in script, "generated psql script must never contain a NUL byte"
    return script, counts, stats

# ------------------------------------------------------------------------------------------------ runner (private cluster or PGHOST)
def find_pg_bin(name):
    pgbin = os.environ.get("PGBIN")
    if pgbin:
        p = os.path.join(pgbin, name)
        if os.path.exists(p): return p
    hb = f"/opt/homebrew/opt/postgresql@17/bin/{name}"
    if os.path.exists(hb): return hb
    p = shutil.which(name)
    if p: return p
    raise FileNotFoundError(f"cannot find {name}; set PGBIN, PATH or PGHOST")

def run_psql(script):
    if os.environ.get("PGHOST") or os.environ.get("PGDATABASE"):
        psql = find_pg_bin("psql")
        with tempfile.NamedTemporaryFile("w", suffix=".sql", encoding="utf-8", delete=False) as tf:
            tf.write(script)
            sql_path = tf.name
        try:
            return subprocess.run([psql, "-X", "-q", "-t", "-A", "-f", sql_path],
                                  capture_output=True, text=True)
        finally:
            try: os.unlink(sql_path)
            except OSError: pass

    initdb, pg_ctl, psql = find_pg_bin("initdb"), find_pg_bin("pg_ctl"), find_pg_bin("psql")
    pgdir = tempfile.mkdtemp(prefix="lvpg.", dir="/private/tmp")
    data = os.path.join(pgdir, "data")
    log = os.path.join(pgdir, "pg.log")
    sql_path = os.path.join(pgdir, "run.sql")
    started = False

    def cleanup():
        nonlocal started
        if started:
            subprocess.run([pg_ctl, "-D", data, "-m", "immediate", "stop"],
                           stdout=subprocess.DEVNULL, stderr=subprocess.DEVNULL)
            started = False
        shutil.rmtree(pgdir, ignore_errors=True)

    def on_signal(signum, _frame):
        cleanup()
        sys.exit(128 + signum)

    old_term = signal.signal(signal.SIGTERM, on_signal)
    old_int = signal.signal(signal.SIGINT, on_signal)
    try:
        subprocess.run(
            [initdb, "-D", data, "-U", "postgres",
             "--encoding=UTF8", "--locale-provider=icu", "--icu-locale=en-US", "--no-sync"],
            check=True, stdout=subprocess.DEVNULL, stderr=subprocess.PIPE, text=True,
        )
        subprocess.run(
            [pg_ctl, "-D", data, "-l", log,
             "-o", f"-c listen_addresses='' -k {pgdir} -c fsync=off -c synchronous_commit=off -c full_page_writes=off",
             "start"],
            check=True, stdout=subprocess.DEVNULL, stderr=subprocess.PIPE, text=True,
        )
        started = True
        with open(sql_path, "w", encoding="utf-8") as f:
            f.write(script)
        return subprocess.run(
            [psql, "-X", "-q", "-t", "-A", "-h", pgdir, "-U", "postgres", "-d", "postgres", "-f", sql_path],
            capture_output=True, text=True,
        )
    finally:
        cleanup()
        signal.signal(signal.SIGTERM, old_term)
        signal.signal(signal.SIGINT, old_int)

def run_bench():
    """Measure lookup time and planner row estimates on 100,000 rows (default collation): both forms vs index-fitting form."""
    initdb, pg_ctl, psql = find_pg_bin("initdb"), find_pg_bin("pg_ctl"), find_pg_bin("psql")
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
        subprocess.run([pg_ctl, "-D", data, "-l", log,
                        "-o", f"-c listen_addresses='' -k {pgdir} -c fsync=off -c synchronous_commit=off -c full_page_writes=off -c shared_buffers=256MB -c work_mem=32MB",
                        "start"],
                       check=True, stdout=subprocess.DEVNULL, stderr=subprocess.PIPE, text=True)
        started = True

        def run_sql(sql_text):
            r = subprocess.run([psql, "-X", "-q", "-t", "-A", "-h", pgdir, "-U", "postgres", "-d", "postgres"],
                               input=sql_text, capture_output=True, text=True)
            if r.returncode != 0:
                raise RuntimeError(f"bench failed:\n{r.stderr}")
            return r.stdout

        ver = run_sql("SELECT current_setting('server_version');").strip()
        run_sql("""
\\set ON_ERROR_STOP on
CREATE UNLOGGED TABLE t_def (s text NOT NULL, a int8 NOT NULL, payload int8 NOT NULL);
INSERT INTO t_def SELECT 'k' || to_char(i, 'FM000000'), i, i FROM generate_series(1, 100000) i;
CREATE UNIQUE INDEX t_def_pk ON t_def (s);
CREATE UNIQUE INDEX t_def_as ON t_def (a, s);
CREATE UNLOGGED TABLE t_dup (s text NOT NULL, a int8 NOT NULL, payload int8 NOT NULL);
INSERT INTO t_dup SELECT 'g' || to_char((i % 1000), 'FM0000'), i % 50, i FROM generate_series(1, 100000) i;
CREATE INDEX t_dup_s ON t_dup (s);
CREATE INDEX t_dup_as ON t_dup (a, s);
CREATE UNLOGGED TABLE t_c (s text NOT NULL, a int8 NOT NULL, payload int8 NOT NULL);
INSERT INTO t_c SELECT 'k' || to_char(i, 'FM000000'), i, i FROM generate_series(1, 100000) i;
CREATE UNIQUE INDEX t_c_pk ON t_c (s COLLATE "C");
CREATE UNIQUE INDEX t_c_as ON t_c (a, s COLLATE "C");
ANALYZE t_def, t_dup, t_c;
""")
        a10 = "{" + ",".join(str(i) for i in range(1, 11)) + "}"
        s10 = "{" + ",".join(f'"k{i:06d}"' for i in range(1, 11)) + "}"
        g10 = "{" + ",".join(f'"g{i:04d}"' for i in range(1, 11)) + "}"
        a100 = "{" + ",".join(str(i) for i in range(1, 101)) + "}"
        s100 = "{" + ",".join(f'"k{i:06d}"' for i in range(1, 101)) + "}"
        cases = [
            # (label, pdecl, fit_sql, both_sql, args)
            ("unique def-idx: = (1 row)", "(text)",
             'SELECT payload FROM t_def WHERE s = $1',
             'SELECT payload FROM t_def WHERE (s = $1 AND s COLLATE "C" = $1)',
             "('k050000'::text)"),
            ("unique def-idx: = ANY (10)", "(text[])",
             'SELECT payload FROM t_def WHERE s = ANY($1)',
             'SELECT payload FROM t_def WHERE (s = ANY($1) AND s COLLATE "C" = ANY($1))',
             f"('{s10}'::text[])"),
            ("unique def-idx: = ANY (100)", "(text[])",
             'SELECT payload FROM t_def WHERE s = ANY($1)',
             'SELECT payload FROM t_def WHERE (s = ANY($1) AND s COLLATE "C" = ANY($1))',
             f"('{s100}'::text[])"),
            ("unique def-idx: EXISTS unnest 2-part (10)", "(int8[], text[])",
             'SELECT payload FROM t_def WHERE EXISTS (SELECT 1 FROM unnest($1, $2) AS u(k0, k1) WHERE t_def.a = u.k0 AND t_def.s = u.k1)',
             'SELECT payload FROM t_def WHERE EXISTS (SELECT 1 FROM unnest($1, $2) AS u(k0, k1) WHERE t_def.a = u.k0 AND t_def.s = u.k1 AND t_def.s COLLATE "C" = u.k1)',
             f"('{a10}'::int8[], '{s10}'::text[])"),
            ("unique def-idx: EXISTS unnest 2-part (100)", "(int8[], text[])",
             'SELECT payload FROM t_def WHERE EXISTS (SELECT 1 FROM unnest($1, $2) AS u(k0, k1) WHERE t_def.a = u.k0 AND t_def.s = u.k1)',
             'SELECT payload FROM t_def WHERE EXISTS (SELECT 1 FROM unnest($1, $2) AS u(k0, k1) WHERE t_def.a = u.k0 AND t_def.s = u.k1 AND t_def.s COLLATE "C" = u.k1)',
             f"('{a100}'::int8[], '{s100}'::text[])"),
            ("non-unique def-idx (100 rows/val): =", "(text)",
             'SELECT payload FROM t_dup WHERE s = $1',
             'SELECT payload FROM t_dup WHERE (s = $1 AND s COLLATE "C" = $1)',
             "('g0050'::text)"),
            ("non-unique def-idx (100 rows/val): = ANY (10)", "(text[])",
             'SELECT payload FROM t_dup WHERE s = ANY($1)',
             'SELECT payload FROM t_dup WHERE (s = ANY($1) AND s COLLATE "C" = ANY($1))',
             f"('{g10}'::text[])"),
            ("unique C-idx on def col: = (1 row)", "(text)",
             'SELECT payload FROM t_c WHERE s COLLATE "C" = $1',
             'SELECT payload FROM t_c WHERE (s = $1 AND s COLLATE "C" = $1)',
             "('k050000'::text)"),
            ("unique C-idx on def col: = ANY (100)", "(text[])",
             'SELECT payload FROM t_c WHERE s COLLATE "C" = ANY($1)',
             'SELECT payload FROM t_c WHERE (s = ANY($1) AND s COLLATE "C" = ANY($1))',
             f"('{s100}'::text[])"),
            ("unique C-idx on def col: EXISTS unnest (100)", "(int8[], text[])",
             'SELECT payload FROM t_c WHERE EXISTS (SELECT 1 FROM unnest($1, $2) AS u(k0, k1) WHERE t_c.a = u.k0 AND t_c.s COLLATE "C" = u.k1)',
             'SELECT payload FROM t_c WHERE EXISTS (SELECT 1 FROM unnest($1, $2) AS u(k0, k1) WHERE t_c.a = u.k0 AND t_c.s = u.k1 AND t_c.s COLLATE "C" = u.k1)',
             f"('{a100}'::int8[], '{s100}'::text[])"),
        ]
        print(f"Both-forms benchmark on PostgreSQL {ver} (100,000 rows, default ICU en-US column, force_generic_plan, median of 5 runs)")
        print(f"  {'Case':<46} | {'Fit ms':>7} | {'Both ms':>7} | {'Est fit':>8} | {'Est both':>8} | {'Ratio':>7} | Plan (both)")
        for lbl, pdecl, fit_sql, both_sql, args in cases:
            def meas(q_sql):
                ms, est, top = [], None, ""
                stmt = ["\\set ON_ERROR_STOP on", "SET plan_cache_mode = force_generic_plan;",
                        f"PREPARE bp{pdecl} AS {q_sql};", f"EXECUTE bp{args};"]
                for i in range(5):
                    stmt.append(f"SELECT 'r:{i}';")
                    stmt.append(f"EXPLAIN (ANALYZE, TIMING OFF, SUMMARY ON) EXECUTE bp{args};")
                out_s = run_sql("\n".join(stmt))
                cur = -1
                for ln in out_s.splitlines():
                    if ln.startswith("r:"):
                        cur = int(ln.split(":")[1])
                    elif cur == 0 and est is None and "rows=" in ln:
                        m = re.search(r"rows=(\d+)", ln)
                        if m: est = int(m.group(1))
                        top = ln.strip().split("  (")[0]
                    elif "Execution Time:" in ln:
                        ms.append(float(ln.split("Execution Time:")[1].strip().split()[0]))
                return statistics.median(ms), est, top
            f_ms, f_est, _ = meas(fit_sql)
            b_ms, b_est, b_top = meas(both_sql)
            ratio = f"{f_est / b_est:.1f}x" if (f_est and b_est) else "-"
            print(f"  {lbl:<46} | {f_ms:7.3f} | {b_ms:7.3f} | {f_est:8d} | {b_est:8d} | {ratio:>7} | {b_top}")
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
    schema = f"cribble_pg_{os.getpid()}" if external else "cribble_pg_filters"
    script, expected_counts, stats = build_script(schema=schema, cleanup_schema=external)
    res = run_psql(script)
    if res.returncode != 0:
        print("psql failed:", res.returncode, file=sys.stderr)
        if res.stderr:
            print(res.stderr, file=sys.stderr)
        return 1

    version = ""
    two_in_ci_rows = None
    wrong = {}
    got_counts = {}
    index_plans = {}
    cur_plan = None
    for line in res.stdout.splitlines():
        if line.startswith("plan_begin:"):
            _, ci, key = line.split(":")
            cur_plan = (int(ci), key)
            index_plans[cur_plan] = []
        elif line.startswith("plan_end:"):
            cur_plan = None
        elif cur_plan is not None:
            index_plans[cur_plan].append(line)
        elif line.startswith("version:"):
            version = line.split(":", 1)[1]
        elif line.startswith("two_in_ci_rows:"):
            two_in_ci_rows = int(line.split(":", 1)[1])
        elif line.startswith("count:"):
            _, sec, val = line.split(":")
            got_counts[sec] = int(val)
        elif line.startswith("wrong:"):
            sec = line.split(":", 2)[1]
            wrong.setdefault(sec, []).append(line)
        elif line.strip():
            wrong.setdefault("unexpected", []).append(line)

    # Check counts matched server execution count
    count_mismatch = []
    for sec, want in expected_counts.items():
        got = got_counts.get(sec)
        if got != want:
            count_mismatch.append((sec, want, got))

    # Evaluate index plans
    plan_wrong = []
    plan_rows = []
    for ci, (cname, _ik, _pt, _tm, mode) in enumerate(PLAN_CASES):
        row = []
        for key, _, _, _ in PLAN_TABLES:
            got_ok = eval_index_plan(mode, index_plans.get((ci, key), []))
            want_ok = plan_expected(cname, key)
            row.append(got_ok)
            if got_ok != want_ok:
                plan_wrong.append((cname, key, want_ok, got_ok, index_plans.get((ci, key), [])))
        plan_rows.append((cname, row))

    nrows, kept, unknown, whole = stats["filter"]
    steps, by_row = stats["seek"]
    print(f"Postgres {version}")
    print(f"filters: {got_counts.get('filter', 0)} on {nrows} rows, {kept} kept, {unknown} unknown, {whole} folded whole; wrong: {len(wrong.get('filter', []))}")
    print(f"seeks: {got_counts.get('seek', 0)} positions, honest or not, both ways, {by_row} by a row value; wrong: {len(wrong.get('seek', []))}")
    print(f"sets of keys: {got_counts.get('keys', 0)}, 1-part and 2-part via unnest, over default/C/ICU-ci columns; wrong: {len(wrong.get('keys1', [])) + len(wrong.get('keys2', []))}")
    if two_in_ci_rows is not None:
        print(f"two-IN diagnostic on 1-row nondeterministic table: {two_in_ci_rows} row(s)")
    for sec, label in (
        ("text", "text collations, NUL ranges, flags precedence"),
        ("ts", "instants (ns rewrite, 4714 BC .. 294276)"),
        ("check", "numeric CHECK (range + min_scale)"),
        ("num", "wide integers & decimals"),
        ("bytes", "bytea (eq, lists, range, order, starts_with)"),
        ("flt", "float8 (-0.0, NaN, +/-inf, filter & order)"),
        ("arr", "array collections (unnest, cardinality)"),
    ):
        wcnt = sum(len(v) for k, v in wrong.items() if k == sec or k.startswith(sec + "_"))
        if sec == "text":
            wcnt = sum(len(v) for k, v in wrong.items() if k in ("eq", "tlist", "starts", "ends", "has", "ends_bare", "nulrange", "flag_prec"))
        elif sec == "num":
            wcnt = sum(len(v) for k, v in wrong.items() if k in ("num", "numlist", "num_scale_eq"))
        elif sec == "bytes":
            wcnt = sum(len(v) for k, v in wrong.items() if k.startswith("bytea_"))
        elif sec == "flt":
            wcnt = sum(len(v) for k, v in wrong.items() if k.startswith("flt_"))
        elif sec == "arr":
            wcnt = sum(len(v) for k, v in wrong.items() if k.startswith("arr_"))
        print(f"{label}: {got_counts.get(sec, 0)} cases; wrong: {wcnt}")

    print(f"index plans (force_generic_plan, seq/bitmap off): {len(PLAN_CASES) * len(PLAN_TABLES)} plans; wrong: {len(plan_wrong)}")
    print("  test               | col C / idx C | col C / idx def | col def / idx C | col def / idx def")
    for cname, row in plan_rows:
        cells = " | ".join(f"{'yes' if ok else 'no':^13}" if i == 0 else f"{'yes' if ok else 'no':^15}" for i, ok in enumerate(row))
        print(f"  {cname:<18} | {cells}")

    if count_mismatch:
        print("COUNT MISMATCH:", count_mismatch, file=sys.stderr)
    for k, vs in wrong.items():
        for w in vs[:3]:
            print(" ", w)
    for u in plan_wrong[:5]:
        print("  plan mismatch:", u[0], u[1], f"want={u[2]} got={u[3]}", u[4])

    total_wrong = sum(len(v) for v in wrong.values()) + len(plan_wrong) + len(count_mismatch)
    return 1 if total_wrong else 0

if __name__ == "__main__":
    sys.exit(main())
