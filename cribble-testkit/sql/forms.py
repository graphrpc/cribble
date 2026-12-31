"""Prints form_vectors.txt: cells that another program than cribble computed, from the rules alone.

A line: what the type holds | the word | the value | the cell, or why there is none.

- An integer in an `INTEGER` is itself. As bytes it is big-endian, in two's complement, in the fewest
  whole bytes that have its bits; in a type with a sign the first bit is turned.
- A decimal is its scale in two bytes, then its coefficient, always with a sign, in the fewest whole
  bytes that hold its digits. One that states no digits has 16 bytes there.
- An instant is counted from 1970, in whole units. A value here is in nanoseconds.
- A text is its own cell, but one with a NUL has none. Here a NUL is spelled `\\0`.
"""


def turned(v, size):
    """Two's complement with the first bit turned is the number above the smallest one."""
    return (v + (1 << (8 * size - 1))).to_bytes(size, "big")


def spelled(v, scale):
    """The number v / 10^scale without a digit that says nothing."""
    digits = str(abs(v)).rjust(scale + 1, "0")
    whole, part = digits[: len(digits) - scale], digits[len(digits) - scale :].rstrip("0")
    return ("-" if v < 0 else "") + whole + ("." + part if part else "")


def written(v, scale):
    """The same with each digit of the scale."""
    digits = str(abs(v)).rjust(scale + 1, "0")
    point = len(digits) - scale
    return ("-" if v < 0 else "") + digits[:point] + ("." + digits[point:] if scale else "")


def blob(cell):
    return f"blob x'{cell.hex().upper()}'"


def line(*parts):
    print(" | ".join(parts))


def around(low, high):
    """The ends, what lies beyond them, and what lies in the middle."""
    return sorted({low - 1, low, low + 1, -1, 0, 1, 42, high - 1, high, high + 1})


def integer(signed, bits, words):
    low, high = (-(1 << (bits - 1)), (1 << (bits - 1)) - 1) if signed else (0, (1 << bits) - 1)
    of = f"{'i' if signed else 'u'}{bits}"
    for word in words:
        for v in around(low, high):
            if not low <= v <= high:
                cell = "Range"
            elif word == "text-number":
                cell = f'text "{spelled(v, 0)}"'
            elif word == "i64":
                cell = f"integer {v}" if -(1 << 63) <= v < 1 << 63 else "Range"
            else:
                size = (int(word[1:]) + 7) // 8
                cell = turned(v, size) if word[0] == "i" else v.to_bytes(size, "big")
                cell = blob(cell)
            line(of, word, str(v), cell)


def decimal(digits, scale, words):
    most = (1 << 127) - 1 if digits is None else 10**digits - 1
    low = -most - 1 if digits is None else -most
    of = f"decimal({'*' if digits is None else digits},{scale})"
    for word in words:
        for v in around(low, most) + [15 * 10**scale // 10]:
            if not low <= v <= most:
                cell = "Range"
            elif word == "text-number":
                cell = f'text "{spelled(v, scale)}"'
            elif word.startswith("coefficient"):
                cell = f"integer {v}" if -(1 << 63) <= v < 1 << 63 else "Range"
            else:
                held = word[len("decimal(") :].split(",")[0]
                size = 16 if held == "*" else 1
                while held != "*" and 10 ** int(held) - 1 >= 1 << (8 * size - 1):
                    size += 1
                cell = blob(scale.to_bytes(2, "big") + turned(v, size))
            line(of, word, written(v, scale), cell)


line("bool", "bool", "false", "integer 0")
line("bool", "bool", "true", "integer 1")
for bits in (8, 16, 21, 32, 63):
    integer(False, bits, ["i64"])
for bits in (8, 16, 32, 64):
    integer(True, bits, ["i64"])
integer(False, 32, ["u64", "i65", "text-number"])
integer(True, 64, ["i65", "i128", "text-number"])
integer(False, 64, ["i64", "u64", "u65", "i65", "u128", "text-number"])
integer(False, 65, ["u65", "i66"])
integer(True, 65, ["i65"])
integer(False, 70, ["u70"])
integer(True, 71, ["i71"])
integer(False, 128, ["u128", "i129", "u256", "text-number", "i64"])
integer(True, 128, ["i128", "text-number", "i64"])
integer(False, 256, ["u256", "text-number"])
integer(True, 256, ["i256", "text-number"])
decimal(4, 2, ["decimal(4,2)", "decimal(18,2)", "coefficient(2)", "text-number"])
decimal(18, 8, ["decimal(18,8)", "decimal(38,8)", "decimal(*,8)", "coefficient(8)", "text-number"])
decimal(20, 8, ["decimal(20,8)", "coefficient(8)"])
decimal(18, 0, ["decimal(18,0)", "coefficient(0)", "text-number"])
decimal(2, 8, ["decimal(2,8)", "text-number"])
decimal(38, 8, ["decimal(38,8)", "decimal(*,8)", "text-number"])
decimal(None, 8, ["decimal(*,8)", "decimal(39,8)", "coefficient(8)", "text-number"])
decimal(76, 18, ["decimal(76,18)", "text-number"])
for value, cell in [("0.0", "0.0"), ("-0.0", "0.0"), ("1.5", "1.5"), ("-1.5", "-1.5"), ("inf", "inf")]:
    line("f64", "f64", value, f"real {cell}")
line("f64", "f64", "NaN", "NotANumber")
for text in ("", "a", "É", "it's"):
    line("text", "text", f'"{text}"', f'text "{text}"')
for text in (r"\0", r"a\0b"):
    line("text", "text", f'"{text}"', "Nul")
line("bytes", "blob", "x''", "blob x''")
line("bytes", "blob", "x'00FF'", "blob x'00FF'")
line("bytes(2)", "blob(2)", "x'00FF'", "blob x'00FF'")
line("bytes(2)", "blob(2)", "x'00'", "Length")
line("bytes(2)", "blob(2)", "x'00FF00'", "Length")
for word, step in [("unix-s", 10**9), ("unix-ms", 10**6), ("unix-us", 10**3), ("unix-ns", 1)]:
    ends = [-(1 << 63) * step, ((1 << 63) - 1) * step]
    for v in [0, 1, -1, 10**6, -(10**6), 1798506600 * 10**9, -(10**9), *ends, ends[0] - step, ends[1] + step]:
        cell = "Finer" if v % step else f"integer {v // step}"
        line("instant", word, str(v), cell if ends[0] <= v <= ends[1] else "Range")
line("flags(5)", "i64", "5", "integer 5")
line("flags(5)", "i64", "2", "Range")
line("flags(5)", "i64", "-1", "Range")
for word, cell in [("i64", "integer 7"), ("u64", blob(bytes(7) + b"\7")), ("coefficient(1)", "integer 70")]:
    line("number", word, "7.00", cell)
line("number", "decimal(4,3)", "7.00", blob(b"\0\3" + turned(7000, 2)))
line("number", "text-number", "7.00", 'text "7"')
line("number", "i64", "7.50", "Finer")
for bits in (63, 64, 127, 128, 191, 192, 256):
    for v in (-(1 << bits), 1 << bits):
        line("number", "text-number", str(v), f'text "{v}"')
line("number", "coefficient(1)", "7.25", "Finer")
