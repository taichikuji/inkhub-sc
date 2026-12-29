#!/usr/bin/env python3
#
# term-geometry.py - how many columns and rows the terminal has, read out of
# the launcher's own source.
#
#   python3 tools/term-geometry.py            -> "68 17"
#   python3 tools/term-geometry.py --cols     -> "68"
#   python3 tools/term-geometry.py --rows     -> "17"
#
#   python3 tools/term-geometry.py --panel 1404 --scale-from 1264   -> "75 19"
#
# THE SECOND FORM IS THE PORTS'. term::COLS and term::ROWS are the Kobo's two
# literals; on a board with a different panel the grid is computed at run time
# by termdraw::fit, from GRID_LEFT, GRID_TOP, CELL_W, CELL_H and where the key
# strip begins. So the same rule again: the numbers are READ from the constants
# that define them, and the arithmetic below is fit()'s own, line for line.
#
# WHY THIS EXISTS
#
# Round 7i's brief says the terminal is 68 by 21, and round 7h had already
# made it 68 by 17: the key strip took a 120 px row of the panel and
# `term::ROWS` is derived from where the keyboard band now starts, so the grid
# gave the height back (mainline/src/libra2-launcher2/libra2-ui/src/keyboard.rs:118-123,
# DEVIATIONS 268). Anything that measures fastfetch's output against a number
# typed into a config or a test would have been measuring against the old one.
#
# So the number is READ, every time, from the constants that define it. That
# crate belongs to another builder and nothing here writes to it.
#
# WHAT IT UNDERSTANDS, AND WHAT IT REFUSES
#
# `pub const NAME: type = <integer arithmetic over other consts>;` in the four
# files below, with `as usize` and friends ignored, and Rust's truncating
# integer division. That is the whole language it speaks. Anything else - a
# function call, a float, a const it cannot find - is an error with the
# expression printed, never a guess, because a guessed terminal size is a
# fastfetch capture that says it fits when it does not.

import argparse
import math
import os
import re
import sys

# module name -> file, in the launcher crate. The atlas is build.rs's, which
# termdraw.rs re-exports (`pub use atlas::{...}`); its constants are generated
# into OUT_DIR at build time from the same literals in build.rs.
SOURCES = {
    "term": "mainline/src/libra2-launcher2/libra2-ui/src/term.rs",
    "keyboard": "mainline/src/libra2-launcher2/libra2-ui/src/keyboard.rs",
    "termdraw": "mainline/src/libra2-launcher2/libra2-ui/src/termdraw.rs",
    "atlas": "mainline/src/libra2-launcher2/libra2-ui/build.rs",
}

# `pub const NAME: TYPE = EXPR;` and build.rs's private `const NAME: TYPE =`.
CONST = re.compile(
    r"^(?:pub )?const (?P<name>[A-Z][A-Z0-9_]*): (?P<type>[A-Za-z0-9]+) =\s*(?P<expr>[^;]+);",
    re.MULTILINE,
)

CAST = re.compile(r"\s+as\s+[a-z][a-z0-9]*")
REF = re.compile(r"(?:crate::)?(?:(?P<mod>[a-z_]+)::)?(?P<name>[A-Z][A-Z0-9_]*)")


class Consts:
    def __init__(self, repo):
        self.tables = {}
        for module, rel in SOURCES.items():
            path = os.path.join(repo, rel)
            try:
                with open(path, "r", encoding="utf-8") as f:
                    text = f.read()
            except OSError as e:
                raise SystemExit("term-geometry: %s: %s" % (rel, e))
            table = {}
            for m in CONST.finditer(text):
                table[m.group("name")] = " ".join(m.group("expr").split())
            self.tables[module] = table
        self.cache = {}

    def value(self, module, name, seen=()):
        key = (module, name)
        if key in self.cache:
            return self.cache[key]
        if key in seen:
            raise SystemExit(
                "term-geometry: %s::%s is defined in terms of itself" % (module, name)
            )
        table = self.tables.get(module)
        if table is None:
            raise SystemExit("term-geometry: no module called %r" % module)
        if name not in table:
            # termdraw re-exports the atlas's constants, and the atlas is
            # generated, so its literals are read from build.rs.
            if module == "termdraw" and name in self.tables["atlas"]:
                return self.value("atlas", name, seen)
            raise SystemExit(
                "term-geometry: %s has no const %s. The launcher's terminal "
                "constants have moved; this script has to move with them "
                "rather than assume a size." % (SOURCES[module], name)
            )
        out = self.evaluate(module, table[name], seen + (key,))
        self.cache[key] = out
        return out

    def evaluate(self, module, expr, seen):
        expr = CAST.sub("", expr)

        def sub(m):
            return str(self.value(m.group("mod") or module, m.group("name"), seen))

        resolved = REF.sub(sub, expr)
        if not re.fullmatch(r"[0-9()+\-*/ ]+", resolved):
            raise SystemExit(
                "term-geometry: cannot evaluate %r (it became %r). This script "
                "reads integer arithmetic and nothing else." % (expr, resolved)
            )
        # Rust's integer division truncates. Every quantity here is positive,
        # so floor division is the same thing, and it is the only division
        # Python will do without turning the result into a float.
        try:
            out = eval(resolved.replace("/", "//"), {"__builtins__": {}}, {})
        except (SyntaxError, ZeroDivisionError) as e:
            raise SystemExit("term-geometry: cannot evaluate %r: %s" % (expr, e))
        if not isinstance(out, int):
            raise SystemExit("term-geometry: %r is not an integer" % expr)
        return out


def fit(consts, panel_w, scale_from):
    """termdraw::fit, in Python, over the same constants.

    Rust's f32::round rounds half away from zero; Python's round() rounds half
    to even, so the rounding is written out rather than borrowed. Every other
    step is integer arithmetic and truncating division, which is what fit()
    does.
    """
    scale = panel_w / scale_from
    at = lambda logical: int(math.floor(logical * scale + 0.5))
    left = at(consts.value("termdraw", "GRID_LEFT"))
    top = at(consts.value("termdraw", "GRID_TOP"))
    band = at(max(consts.value("keyboard", "STRIP_TOP"), 0))
    cell_w = consts.value("termdraw", "CELL_W")
    cell_h = consts.value("termdraw", "CELL_H")
    cols = max(max(panel_w - 2 * left, 0) // cell_w, 1)
    rows = max(max(band - top, 0) // cell_h, 1)
    return cols, rows


def main(argv):
    ap = argparse.ArgumentParser(description="The terminal's grid, from the launcher's source.")
    ap.add_argument("--repo", default=".", help="the repository root (default: .)")
    ap.add_argument("--cols", action="store_true", help="print the columns only")
    ap.add_argument("--rows", action="store_true", help="print the rows only")
    ap.add_argument("--panel", type=int,
                    help="a panel width in pixels: answer termdraw::fit for it")
    ap.add_argument("--scale-from", type=int, default=1264,
                    help="the logical width the shared UI is laid out at (default: 1264)")
    args = ap.parse_args(argv)

    consts = Consts(os.path.abspath(args.repo))
    if args.panel:
        if args.panel < 1 or args.scale_from < 1:
            raise SystemExit("term-geometry: a %dpx panel is not a panel" % args.panel)
        cols, rows = fit(consts, args.panel, args.scale_from)
    else:
        cols = consts.value("term", "COLS")
        rows = consts.value("term", "ROWS")
    if cols < 1 or rows < 1:
        raise SystemExit("term-geometry: a %dx%d terminal is not a terminal" % (cols, rows))

    if args.cols and args.rows:
        raise SystemExit("term-geometry: --cols and --rows ask for different things")
    if args.cols:
        print(cols)
    elif args.rows:
        print(rows)
    else:
        print("%d %d" % (cols, rows))
    return 0


if __name__ == "__main__":
    sys.exit(main(sys.argv[1:]))
