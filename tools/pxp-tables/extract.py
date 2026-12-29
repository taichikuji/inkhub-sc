#!/usr/bin/env python3
# SPDX-License-Identifier: GPL-2.0
"""Extract the PXP WFE register write tables from the vendor GPL driver.

Runs inside the build container, where the vendor kernel sources sit in the
libra2-linux-build docker volume. See tools/pxp-tables/README.md for what the
tables are and how to regenerate them, and docs/plans/round-19b-pxp-tables.md
for why they exist.

The rule this tool exists to enforce: nothing is typed by hand. Every constant
value in the output is the vendor's own expression, compiled against the
vendor's own register header by the host C compiler. Every per-update value is
carried across as source text with the identifiers it depends on listed beside
it. Anything this tool cannot account for is a hard error, never a silent skip.

usage:
  extract.py --source PXP_DMA_V3_C --header REGS_PXP_V3_H --out-dir DIR
             [--cc gcc]
"""

import argparse
import hashlib
import json
import os
import re
import subprocess
import sys
import tempfile
import textwrap

TOOL = "tools/pxp-tables/extract.py"
TOOL_VERSION = "1"

SOURCE_BASENAME = "pxp_dma_v3.c"
HEADER_BASENAME = "regs-pxp_v3.h"
VENDOR_DIR = "drivers/dma/pxp"

# The functions to extract, in output order, each with the reason it is here.
#
# The first nine are named by docs/plans/round-19b-pxp-tables.md. The last four
# are additions, and the reason column says why each one earns its place; they
# are also called out in the README and in the DEVIATIONS item, because the
# brief did not ask for them.
FUNCTIONS = [
    ("pxp_wfe_a_configure_v3p",
     "brief: the V3P working-buffer build, static configuration"),
    ("pxp_wfe_a_process_v3p",
     "brief: the V3P working-buffer build, per-update programming"),
    ("pxp_lut_cleanup_multiple_v3p",
     "brief: the lazy LUT scrub written through the WFE_B stage registers"),
    ("pxp_wfe_b_configure",
     "brief: REAGL and REAGL-D, static configuration"),
    ("pxp_wfe_b_process",
     "brief: REAGL and REAGL-D, per-update programming"),
    ("pxp_histogram_enable",
     "brief: HIST_B, the AUTO histogram, enabled per update"),
    ("pxp_histogram_status_report",
     "brief: HIST_B, the AUTO histogram status read in the IRQ handler"),
    ("pxp_collision_detection_enable",
     "brief: HIST_A, collision detection, enabled per update"),
    ("pxp_collision_status_report",
     "brief: HIST_A, the collision report read in the IRQ handler"),
    ("pxp_histogram_disable",
     "addition: called from the same IRQ handler site as the status report "
     "(pxp_dma_v3.c:1660), so replaying the status read without it leaves "
     "HIST_B enabled and uncleared"),
    ("pxp_collision_detection_disable",
     "addition: called from the same IRQ handler site as the status report "
     "(pxp_dma_v3.c:1659), same reason"),
    ("pxp_lut_status_set_v3p",
     "addition: pxp_luts_activate loops over this, and the survey's phase B "
     "names the 64-bit LUT bitmaps as part of the table set"),
    ("pxp_lut_status_clr_v3p",
     "addition: pxp_luts_deactivate loops over this, same reason"),
]

# Every preprocessor name pxp_dma_v3.c tests, and whether the vendor's own
# build defines it. Names the file #defines itself are resolved from the file
# and do not need an entry. Anything else is a hard error, so a new vendor drop
# with a new conditional cannot be resolved by accident.
#
# Only two of these fall inside an extracted function (NIGHT_MODE, from the
# file's own #define, and CONFIG_REAGLD_ALGO_CHECK); the rest are here so the
# whole-file pass can run without guessing.
CONDITIONALS = {
    "CONFIG_REAGLD_ALGO_CHECK": (
        False,
        "not a Kconfig symbol: the string appears nowhere in the vendor tree "
        "except the #ifdef itself, so it can never be defined"),
    "CONFIG_MXC_FPGA_M4_TEST": (
        False,
        "FPGA bring-up test code, not a Kconfig symbol in the vendor tree"),
    "DEBUG": (
        False,
        "defined only for a file built with -DDEBUG, which "
        "drivers/dma/pxp/Makefile does not do"),
    "CONFIG_PM": (
        True, "CONFIG_PM=y in arch/arm/configs/imx_v7_kobo_defconfig"),
    "CONFIG_PM_SLEEP": (
        True, "CONFIG_PM_SLEEP=y in arch/arm/configs/imx_v7_kobo_defconfig"),
}

# MMIO accessors this tool understands. The set actually used is discovered
# from the source and reported; anything outside this allowlist is a hard
# error rather than a write silently dropped on the floor.
WRITE_ACCESSORS = {
    "__raw_writel", "writel", "writel_relaxed", "iowrite32", "__raw_writew",
    "writew", "__raw_writeb", "writeb",
}
READ_ACCESSORS = {
    "__raw_readl", "readl", "readl_relaxed", "ioread32", "__raw_readw",
    "readw", "__raw_readb", "readb",
}
ACCESSOR_RE = re.compile(
    r"\b((?:__)?(?:raw_)?(?:io)?(?:write|read)(?:[bwlq]|32|16|8)"
    r"(?:_relaxed)?)\s*\(")

# Register bases the vendor writes through. Both name the same mapping of the
# PXP block: pxp->base is the per-device pointer, pxp_reg_base the file-scope
# copy of it (pxp_dma_v3.c assigns one from the other at probe).
REG_BASES = {"pxp->base", "pxp_reg_base"}

# Words that may appear in an expression without making it depend on driver
# state. Kernel integer types, so a cast does not turn a constant into a slot.
TYPE_WORDS = {
    "u8", "u16", "u32", "u64", "s8", "s16", "s32", "s64",
    "int", "unsigned", "signed", "long", "short", "char", "void", "const",
}

IDENT_RE = re.compile(r"\b[A-Za-z_][A-Za-z0-9_]*\b")
DEST_RE = re.compile(
    r"^(?P<base>pxp->base|pxp_reg_base)\s*\+\s*"
    r"(?P<reg>HW_PXP_[A-Za-z0-9_]+)"
    r"(?:\s*\+\s*(?P<disp>0[xX][0-9a-fA-F]+|[0-9]+))?$")

KEYWORDS_BLOCK = ("if", "for", "while", "switch", "do", "else")


class Fail(Exception):
    """Something the tool refuses to guess at."""


def die(msg):
    raise Fail(msg)


# ---------------------------------------------------------------------------
# lexical helpers


def blank_comments_and_strings(text, keep_strings=False):
    """Return text with comments (and string bodies) replaced by spaces.

    Newlines are preserved, so every position in the result maps to the same
    position in the input and line numbers stay honest. With keep_strings the
    string bodies survive, which is what the expression text a human reads is
    sliced from; the copy this tool scans has them blanked, so a brace or a
    parenthesis inside a string cannot throw the statement walk off.
    """
    out = list(text)
    i, n = 0, len(text)
    while i < n:
        c = text[i]
        if c == "/" and i + 1 < n and text[i + 1] == "*":
            j = text.find("*/", i + 2)
            if j < 0:
                die("unterminated block comment at offset %d" % i)
            j += 2
            for k in range(i, j):
                if out[k] != "\n":
                    out[k] = " "
            i = j
        elif c == "/" and i + 1 < n and text[i + 1] == "/":
            j = text.find("\n", i)
            if j < 0:
                j = n
            for k in range(i, j):
                out[k] = " "
            i = j
        elif c in "\"'":
            quote = c
            j = i + 1
            while j < n:
                if text[j] == "\\":
                    j += 2
                    continue
                if text[j] == quote:
                    break
                if text[j] == "\n":
                    die("unterminated string literal at offset %d" % i)
                j += 1
            if j >= n:
                die("unterminated string literal at offset %d" % i)
            if not keep_strings:
                for k in range(i + 1, j):
                    out[k] = " "
            i = j + 1
        else:
            i += 1
    return "".join(out)


def line_starts(text):
    starts = [0]
    for m in re.finditer("\n", text):
        starts.append(m.end())
    return starts


def line_of(starts, pos):
    lo, hi = 0, len(starts) - 1
    while lo < hi:
        mid = (lo + hi + 1) // 2
        if starts[mid] <= pos:
            lo = mid
        else:
            hi = mid - 1
    return lo + 1


# ---------------------------------------------------------------------------
# the conditional-compilation pass


def preprocess(text):
    """Blank out the regions of `text` the compiler would not see.

    Handles #ifdef, #ifndef, #if 0, #if 1, #else and #endif only. Every other
    conditional form, and every name whose definedness this tool cannot settle
    from the file itself or from KNOWN_UNDEFINED, is a hard error.

    Returns (blanked_text, defines_taken, occurrences). defines_taken records
    the definedness decision made for each conditional name; occurrences is
    (name, line) per #ifdef or #ifndef, so the caller can report the ones that
    actually fall inside an extracted function.
    """
    lines = text.split("\n")
    defines = set()
    taken = {}
    occurrences = []
    stack = []          # list of [active_here, seen_else, parent_active]
    keep = [True] * len(lines)

    directive = re.compile(r"^\s*#\s*(\w+)\s*(.*)$")
    for idx, line in enumerate(lines):
        m = directive.match(line)
        active = all(f[0] for f in stack)
        if not m:
            keep[idx] = active
            continue
        keep[idx] = False       # directives are never code
        word, rest = m.group(1), m.group(2).strip()
        rest = re.sub(r"/\*.*?\*/", "", rest).strip()
        rest = re.sub(r"//.*$", "", rest).strip()
        if word in ("ifdef", "ifndef"):
            name = rest.split()[0] if rest else ""
            if not name:
                die("line %d: #%s with no name" % (idx + 1, word))
            defined = macro_defined(name, defines, taken, idx + 1)
            occurrences.append((name, idx + 1))
            cond = defined if word == "ifdef" else not defined
            stack.append([active and cond, False, active])
        elif word == "if":
            if rest == "0":
                stack.append([False, False, active])
            elif rest == "1":
                stack.append([active, False, active])
            else:
                die("line %d: #if %s is not a form this tool evaluates"
                    % (idx + 1, rest))
        elif word == "elif":
            die("line %d: #elif is not a form this tool evaluates" % (idx + 1))
        elif word == "else":
            if not stack:
                die("line %d: #else with no #if" % (idx + 1))
            frame = stack[-1]
            if frame[1]:
                die("line %d: second #else in one conditional" % (idx + 1))
            frame[1] = True
            frame[0] = frame[2] and not frame[0]
        elif word == "endif":
            if not stack:
                die("line %d: #endif with no #if" % (idx + 1))
            stack.pop()
        elif word == "define" and active:
            name = rest.split("(")[0].split()[0] if rest else ""
            if name:
                defines.add(name)
        elif word == "undef" and active:
            name = rest.split()[0] if rest else ""
            defines.discard(name)
    if stack:
        die("unbalanced conditional compilation at end of file")

    out = []
    for idx, line in enumerate(lines):
        out.append(line if keep[idx] else " " * len(line))
    return "\n".join(out), taken, occurrences


def macro_defined(name, defines, taken, lineno):
    if name in defines:
        taken[name] = {"defined": True,
                       "why": "#define in %s" % SOURCE_BASENAME}
        return True
    if name in CONDITIONALS:
        defined, why = CONDITIONALS[name]
        taken[name] = {"defined": defined, "why": why}
        return defined
    die("line %d: cannot settle whether %s is defined. Add it to "
        "CONDITIONALS with a reason, or fix the source scan."
        % (lineno, name))


# ---------------------------------------------------------------------------
# function bodies


def find_function(code, name):
    """Return (decl_pos, body_open, body_close) for a function definition."""
    pat = re.compile(
        r"^(?:static\s+)?[A-Za-z_][A-Za-z0-9_ \t*]*\b" + re.escape(name)
        + r"\s*\(", re.M)
    hits = []
    for m in pat.finditer(code):
        # A prototype ends in ');' with no body. Find the first '{' or ';'
        # after the closing paren of the argument list.
        depth = 0
        i = m.end() - 1
        while i < len(code):
            if code[i] == "(":
                depth += 1
            elif code[i] == ")":
                depth -= 1
                if depth == 0:
                    break
            i += 1
        j = i + 1
        while j < len(code) and code[j] in " \t\n":
            j += 1
        if j < len(code) and code[j] == "{":
            hits.append((m.start(), j))
    if not hits:
        die("no definition of %s found" % name)
    if len(hits) > 1:
        die("%d definitions of %s found" % (len(hits), name))
    decl, open_brace = hits[0]
    depth = 0
    k = open_brace
    while k < len(code):
        if code[k] == "{":
            depth += 1
        elif code[k] == "}":
            depth -= 1
            if depth == 0:
                return decl, open_brace, k
        k += 1
    die("unterminated body for %s" % name)


# ---------------------------------------------------------------------------
# statement walk


class Walker:
    """Walks a function body, collecting accessor calls with their guards."""

    def __init__(self, code, raw, starts, fname):
        self.code = code        # comments and strings blanked
        self.raw = raw          # the source as written
        self.starts = starts
        self.fname = fname
        self.calls = []         # accessor calls, in order
        self.helper_calls = []  # calls to other functions, in order

    def line(self, pos):
        return line_of(self.starts, pos)

    def skip_ws(self, i, end):
        while i < end and self.code[i] in " \t\n\r":
            i += 1
        return i

    def match_paren(self, i, end):
        """i is at '('. Return the index just past the matching ')'."""
        depth = 0
        while i < end:
            if self.code[i] == "(":
                depth += 1
            elif self.code[i] == ")":
                depth -= 1
                if depth == 0:
                    return i + 1
            i += 1
        die("%s: unbalanced parentheses" % self.fname)

    def match_brace(self, i, end):
        depth = 0
        while i < end:
            if self.code[i] == "{":
                depth += 1
            elif self.code[i] == "}":
                depth -= 1
                if depth == 0:
                    return i + 1
            i += 1
        die("%s: unbalanced braces" % self.fname)

    def keyword_at(self, i, end):
        m = re.match(r"[A-Za-z_][A-Za-z0-9_]*", self.code[i:end])
        if not m:
            return None
        word = m.group(0)
        return word if word in KEYWORDS_BLOCK else None

    def statements(self, i, end, guards):
        """Walk a statement list in [i, end), collecting calls."""
        while True:
            i = self.skip_ws(i, end)
            if i >= end:
                return
            ch = self.code[i]
            if ch == ";":
                i += 1
                continue
            if ch == "}":
                return
            if ch == "{":
                close = self.match_brace(i, end)
                self.statements(i + 1, close - 1, guards)
                i = close
                continue
            word = self.keyword_at(i, end)
            if word in ("if", "for", "while", "switch"):
                head_open = self.skip_ws(i + len(word), end)
                if head_open >= end or self.code[head_open] != "(":
                    die("%s: '%s' without a condition at line %d"
                        % (self.fname, word, self.line(i)))
                head_close = self.match_paren(head_open, end)
                cond = normalise(self.code[head_open + 1:head_close - 1])
                kind = "if" if word == "if" else word
                desc = {"kind": kind, "cond": cond,
                        "line": self.line(i), "sense": "then"}
                body_end = self.body(head_close, end, guards + [desc])
                i = body_end
                if kind == "if":
                    j = self.skip_ws(i, end)
                    if self.code[j:j + 4] == "else" and not re.match(
                            r"[A-Za-z0-9_]", self.code[j + 4:j + 5] or " "):
                        edesc = {"kind": "if", "cond": cond,
                                 "line": self.line(j), "sense": "else"}
                        i = self.body(j + 4, end, guards + [edesc])
                continue
            if word == "else":
                die("%s: 'else' with no 'if' at line %d"
                    % (self.fname, self.line(i)))
            if word == "do":
                die("%s: do/while at line %d is not a form this tool walks"
                    % (self.fname, self.line(i)))
            # A plain statement: everything up to the next ';' at depth zero.
            i = self.plain(i, end, guards)

    def body(self, i, end, guards):
        """Walk the body of a control statement. Returns the position after."""
        i = self.skip_ws(i, end)
        if i < end and self.code[i] == "{":
            close = self.match_brace(i, end)
            self.statements(i + 1, close - 1, guards)
            return close
        # A single unbraced statement.
        return self.statements_one(i, end, guards)

    def statements_one(self, i, end, guards):
        i = self.skip_ws(i, end)
        if i >= end:
            return end
        word = self.keyword_at(i, end)
        if word in ("if", "for", "while", "switch"):
            head_open = self.skip_ws(i + len(word), end)
            head_close = self.match_paren(head_open, end)
            cond = normalise(self.code[head_open + 1:head_close - 1])
            desc = {"kind": "if" if word == "if" else word, "cond": cond,
                    "line": self.line(i), "sense": "then"}
            after = self.body(head_close, end, guards + [desc])
            if word == "if":
                j = self.skip_ws(after, end)
                if self.code[j:j + 4] == "else" and not re.match(
                        r"[A-Za-z0-9_]", self.code[j + 4:j + 5] or " "):
                    edesc = {"kind": "if", "cond": cond,
                             "line": self.line(j), "sense": "else"}
                    after = self.body(j + 4, end, guards + [edesc])
            return after
        return self.plain(i, end, guards)

    def plain(self, i, end, guards):
        start = i
        depth = 0
        while i < end:
            c = self.code[i]
            if c in "([":
                depth += 1
            elif c in ")]":
                depth -= 1
            elif c == "{":
                close = self.match_brace(i, end)
                i = close
                continue
            elif c == ";" and depth == 0:
                i += 1
                break
            i += 1
        self.harvest(start, i, guards)
        return i

    def harvest(self, start, end, guards):
        """Record every accessor call and helper call in [start, end)."""
        seg = self.code[start:end]
        for m in ACCESSOR_RE.finditer(seg):
            name = m.group(1)
            pos = start + m.start(1)
            open_paren = start + m.end() - 1
            close = self.match_paren(open_paren, end)
            self.calls.append({
                "accessor": name,
                "pos": pos,
                "args_start": open_paren + 1,
                "args_end": close - 1,
                "stmt_start": start,
                "stmt_end": end,
                "line": self.line(pos),
                "guards": list(guards),
            })
        for m in re.finditer(r"([A-Za-z_][A-Za-z0-9_]*)\s*\(", seg):
            name = m.group(1)
            if name in WRITE_ACCESSORS or name in READ_ACCESSORS:
                continue
            self.helper_calls.append({
                "name": name,
                "pos": start + m.start(1),
                "line": self.line(start + m.start(1)),
                "guards": list(guards),
            })


def normalise(text):
    """Collapse an expression to one line of single-spaced text."""
    return re.sub(r"\s+", " ", text).strip()


def split_args(text, base=0):
    """Split a comma-separated argument list at depth zero.

    Returns spans into the original text rather than substrings, so the caller
    can slice whichever variant of the source it wants (the scanning copy has
    comments and string bodies blanked out; the text a human reads does not).
    """
    spans, depth, last = [], 0, 0
    for i, c in enumerate(text):
        if c in "([":
            depth += 1
        elif c in ")]":
            depth -= 1
        elif c == "," and depth == 0:
            spans.append((base + last, base + i))
            last = i + 1
    spans.append((base + last, base + len(text)))
    return spans


# ---------------------------------------------------------------------------
# classification


def classify(expr, header_macros):
    """Return (is_constant, deps) for a value expression."""
    deps = []
    constant = True
    for ident in IDENT_RE.findall(expr):
        if ident in header_macros or ident in TYPE_WORDS:
            continue
        constant = False
        if ident in WRITE_ACCESSORS or ident in READ_ACCESSORS:
            continue
        if ident not in deps:
            deps.append(ident)
    return constant, deps


def header_macro_names(header_text):
    return set(re.findall(r"^\s*#\s*define\s+([A-Za-z_][A-Za-z0-9_]*)",
                          header_text, re.M))


def header_register_values(header_text):
    """HW_PXP_* offset macros, name to value."""
    out = {}
    for name, value in re.findall(
            r"^\s*#\s*define\s+(HW_PXP_[A-Za-z0-9_]+)\s+\((0[xX][0-9a-fA-F]+)\)",
            header_text, re.M):
        out[name] = int(value, 16)
    return out


# ---------------------------------------------------------------------------
# compiling the constant expressions


def compile_values(exprs, header_path, cc):
    """Compile each expression against the vendor header. No hand evaluation.

    `exprs` is a list of (tag, expression text). Returns {tag: int}.
    """
    if not exprs:
        return {}
    src = []
    src.append("/* Generated by %s. Not checked in. */" % TOOL)
    src.append("#include <stdio.h>")
    src.append("typedef unsigned char u8;")
    src.append("typedef unsigned short u16;")
    src.append("typedef unsigned int u32;")
    src.append("typedef unsigned long long u64;")
    src.append('#include "%s"' % HEADER_BASENAME)
    src.append("int main(void)")
    src.append("{")
    for tag, expr in exprs:
        src.append('\tprintf("%s 0x%08x\\n", "' + tag + '", (unsigned int)('
                   + expr + "));")
    src.append("\treturn 0;")
    src.append("}")
    text = "\n".join(src) + "\n"

    with tempfile.TemporaryDirectory(prefix="pxp-tables-") as work:
        cfile = os.path.join(work, "eval.c")
        binary = os.path.join(work, "eval")
        with open(cfile, "w", encoding="ascii") as fh:
            fh.write(text)
        cmd = [cc, "-std=gnu99", "-Wall", "-Werror",
               "-I", os.path.dirname(os.path.abspath(header_path)),
               "-o", binary, cfile]
        proc = subprocess.run(cmd, capture_output=True, text=True)
        if proc.returncode != 0:
            die("the constant-expression translation unit did not compile:\n"
                + proc.stdout + proc.stderr)
        proc = subprocess.run([binary], capture_output=True, text=True)
        if proc.returncode != 0:
            die("the constant-expression program did not run:\n"
                + proc.stdout + proc.stderr)

    values = {}
    for line in proc.stdout.splitlines():
        tag, _, value = line.partition(" ")
        values[tag] = int(value, 16)
    if len(values) != len(exprs):
        die("expected %d compiled values, got %d" % (len(exprs), len(values)))
    return values


# ---------------------------------------------------------------------------
# extraction


def extract(source_path, header_path, cc):
    with open(source_path, "r", encoding="utf-8", errors="strict") as fh:
        source_raw = fh.read()
    with open(header_path, "r", encoding="utf-8", errors="strict") as fh:
        header_raw = fh.read()

    header_macros = header_macro_names(header_raw)
    reg_values = header_register_values(header_raw)

    blanked = blank_comments_and_strings(source_raw)
    readable = blank_comments_and_strings(source_raw, keep_strings=True)
    code, defines_taken, occurrences = preprocess(blanked)
    starts = line_starts(source_raw)

    functions = []
    pending = []                # (tag, expr) for the one compile run
    write_accessors_seen = []
    read_accessors_seen = []
    fn_spans = []

    for name, why in FUNCTIONS:
        decl, open_brace, close_brace = find_function(code, name)
        fn_spans.append((line_of(starts, decl), line_of(starts, close_brace)))
        walker = Walker(code, source_raw, starts, name)
        walker.statements(open_brace + 1, close_brace, [])

        writes, reads = [], []
        for call in walker.calls:
            accessor = call["accessor"]
            args = split_args(code[call["args_start"]:call["args_end"]],
                              call["args_start"])
            if accessor in WRITE_ACCESSORS:
                if len(args) != 2:
                    die("%s line %d: %s takes %d arguments, expected 2"
                        % (name, call["line"], accessor, len(args)))
                value_expr = normalise(readable[args[0][0]:args[0][1]])
                dest_expr = normalise(readable[args[1][0]:args[1][1]])
                if accessor not in write_accessors_seen:
                    write_accessors_seen.append(accessor)
            elif accessor in READ_ACCESSORS:
                if len(args) != 1:
                    die("%s line %d: %s takes %d arguments, expected 1"
                        % (name, call["line"], accessor, len(args)))
                value_expr = None
                dest_expr = normalise(readable[args[0][0]:args[0][1]])
                if accessor not in read_accessors_seen:
                    read_accessors_seen.append(accessor)
            else:
                die("%s line %d: %s is not an accessor this tool knows. Add "
                    "it to WRITE_ACCESSORS or READ_ACCESSORS, or the write "
                    "would be dropped." % (name, call["line"], accessor))

            m = DEST_RE.match(dest_expr)
            if not m:
                die("%s line %d: destination %r is not BASE + HW_PXP_REG "
                    "[+ literal]" % (name, call["line"], dest_expr))
            base = m.group("base")
            reg = m.group("reg")
            if base not in REG_BASES:
                die("%s line %d: unknown register base %r"
                    % (name, call["line"], base))
            if reg not in reg_values:
                die("%s line %d: %s is not an HW_PXP_* offset in %s"
                    % (name, call["line"], reg, HEADER_BASENAME))
            disp = int(m.group("disp"), 0) if m.group("disp") else 0

            entry = {
                "line": call["line"],
                "accessor": accessor,
                "base": base,
                "reg": reg,
                "disp": disp,
                "off": reg_values[reg] + disp,
                "guard": [
                    {"kind": g["kind"], "sense": g["sense"],
                     "cond": g["cond"], "line": g["line"]}
                    for g in call["guards"]
                ],
            }
            if entry["off"] > 0xFFFF:
                die("%s line %d: offset 0x%x does not fit a u16"
                    % (name, call["line"], entry["off"]))

            if value_expr is None:
                # For a read, the useful text is the whole statement: what the
                # vendor does with the value is the part a driver has to copy.
                stmt = normalise(readable[call["stmt_start"]:
                                          call["stmt_end"]])
                entry["expr"] = stmt
                entry["expr_lines"] = raw_lines(source_raw, starts,
                                                call["stmt_start"],
                                                call["stmt_end"])
                entry["deps"] = []
                reads.append(entry)
                continue

            constant, deps = classify(value_expr, header_macros)
            in_loop = any(g["kind"] in ("for", "while", "switch")
                          for g in call["guards"])
            guarded = bool(call["guards"])
            entry["expr"] = value_expr
            entry["expr_lines"] = raw_lines(source_raw, starts,
                                            call["args_start"],
                                            call["args_end"])
            entry["deps"] = deps
            entry["constant_expression"] = constant
            if in_loop:
                entry["kind"] = "loop"
            elif constant and not guarded:
                entry["kind"] = "const"
            elif constant and guarded:
                entry["kind"] = "const_guarded"
            else:
                entry["kind"] = "slot"
            if constant:
                tag = "%s_%d" % (name, len(writes))
                pending.append((tag, value_expr))
                entry["_tag"] = tag
            writes.append(entry)

        for idx, entry in enumerate(writes):
            entry["seq"] = idx
        for idx, entry in enumerate(reads):
            entry["seq"] = idx

        # A read can sit inside a write's value expression: the vendor's
        # read-modify-write of a LUT bitmap, for one. Say so, or the read
        # table looks like an extra bus cycle that is not there.
        write_spans = [(c["args_start"], c["args_end"]) for c in walker.calls
                       if c["accessor"] in WRITE_ACCESSORS]
        for entry, call in zip(reads, [c for c in walker.calls
                                       if c["accessor"] in READ_ACCESSORS]):
            entry["nested_in_write"] = any(
                lo < call["pos"] < hi for lo, hi in write_spans)

        helpers = []
        for call in walker.helper_calls:
            callee = call["name"]
            if callee not in SAME_FILE_WRITERS:
                continue
            helpers.append({
                "line": call["line"],
                "callee": callee,
                "guard": [
                    {"kind": g["kind"], "sense": g["sense"],
                     "cond": g["cond"], "line": g["line"]}
                    for g in call["guards"]
                ],
            })

        functions.append({
            "name": name,
            "why": why,
            "line": line_of(starts, decl),
            "writes": writes,
            "reads": reads,
            "calls": helpers,
        })

    values = compile_values(pending, header_path, cc)
    for fn in functions:
        for entry in fn["writes"]:
            tag = entry.pop("_tag", None)
            if tag is not None:
                entry["val"] = values[tag]

    for fn in functions:
        counts = {
            "writes": len(fn["writes"]),
            "const": sum(1 for w in fn["writes"] if w["kind"] == "const"),
            "const_guarded":
                sum(1 for w in fn["writes"] if w["kind"] == "const_guarded"),
            "slots": sum(1 for w in fn["writes"] if w["kind"] == "slot"),
            "loops": sum(1 for w in fn["writes"] if w["kind"] == "loop"),
            "reads": len(fn["reads"]),
        }
        if counts["writes"] != (counts["const"] + counts["const_guarded"]
                                + counts["slots"] + counts["loops"]):
            die("%s: a write was not classified" % fn["name"])
        fn["counts"] = counts

    # Only the conditionals that decide something inside an extracted function
    # are worth recording; the rest were resolved so the whole-file pass could
    # run at all.
    inside = {}
    for cname, lineno in occurrences:
        if any(lo <= lineno <= hi for lo, hi in fn_spans):
            inside[cname] = defines_taken[cname]

    return {
        "tool": TOOL,
        "tool_version": TOOL_VERSION,
        "source": {"path": "%s/%s" % (VENDOR_DIR, SOURCE_BASENAME),
                   "md5": hashlib.md5(source_raw.encode()).hexdigest()},
        "header": {"path": "%s/%s" % (VENDOR_DIR, HEADER_BASENAME),
                   "md5": hashlib.md5(header_raw.encode()).hexdigest()},
        "conditionals": dict(sorted(inside.items())),
        "write_accessors": write_accessors_seen,
        "read_accessors": read_accessors_seen,
        "register_bases": sorted(REG_BASES),
        "functions": functions,
    }


# Functions in pxp_dma_v3.c that themselves write PXP registers. A call to one
# of these from inside an extracted function is recorded, because a replay of
# the table alone would be short of whatever the callee writes.
SAME_FILE_WRITERS = {
    "pxp_sram_init",
    "pxp_luts_activate",
    "pxp_luts_deactivate",
    "pxp_lut_status_set",
    "pxp_lut_status_set_v3p",
    "pxp_lut_status_clr",
    "pxp_lut_status_clr_v3p",
    "pxp_lut_cleanup_multiple",
    "pxp_lut_cleanup_multiple_v3p",
    "pxp_soft_reset",
    "pxp_histogram_enable",
    "pxp_histogram_disable",
    "pxp_collision_detection_enable",
    "pxp_collision_detection_disable",
}


def raw_lines(source_raw, starts, begin, end):
    """The source lines an expression spans, verbatim but dedented.

    Trailing space is cut and the common leading indentation removed, so the
    quoted statement reads as a block rather than drifting with whatever depth
    the vendor happened to write it at. Tabs are expanded to eight so the
    dedent cannot depend on how a viewer renders them.
    """
    first = line_of(starts, begin)
    last = line_of(starts, end)
    out = []
    for n in range(first, last + 1):
        lo = starts[n - 1]
        hi = starts[n] - 1 if n < len(starts) else len(source_raw)
        out.append(source_raw[lo:hi].expandtabs(8).rstrip())
    body = [ln for ln in out if ln.strip()]
    if body:
        pad = min(len(ln) - len(ln.lstrip()) for ln in body)
        out = [ln[pad:] if ln.strip() else ln for ln in out]
    return out


# ---------------------------------------------------------------------------
# emitting


def c_string_lines(text, indent, width=78):
    """Split a long expression into adjacent C string literals, one per line.

    Adjacent literals concatenate, so this changes nothing but the shape of
    the file. A short expression stays on its own line.
    """
    escaped = text.replace("\\", "\\\\").replace('"', '\\"')
    room = width - len(indent.expandtabs(8)) - 2
    if len(escaped) <= room:
        return ['"' + escaped + '"']
    out, cur = [], ""
    for word in escaped.split(" "):
        piece = (cur + " " + word) if cur else word
        if cur and len(piece) > room - 1:
            out.append('"' + cur + ' "')
            cur = word
        else:
            cur = piece
    if cur:
        out.append('"' + cur + '"')
    return out


def plural(n, word):
    return word if n == 1 else word + "s"


def emit_slot_entry(out, off, expr):
    """One { offset, expression } row, its string split to keep lines short."""
    parts = c_string_lines(expr, "\t\t")
    if len(parts) == 1:
        one = "\t{ 0x%04x, %s }," % (off, parts[0])
        if len(one.expandtabs(8)) <= 79:
            out.append(one)
            return
    out.append("\t{ 0x%04x," % off)
    for part in parts:
        out.append("\t\t%s" % part)
    out.append("\t},")


def wrap_inner(text, width=76):
    """Wrap prose into '\t * ' lines inside a comment already opened."""
    return textwrap.wrap(text, width=width, initial_indent="\t * ",
                         subsequent_indent="\t *   ")


def csafe(text):
    """Vendor text quoted inside a generated block comment: a "*/" in it
    would close the comment early (the vendor writes /*TODO check*/ inline at
    pxp_dma_v3.c:3875), so the terminator is split with a space."""
    return text.replace("*/", "* /")


def wrap_comment_block(text, indent, width=78):
    """Wrap prose into an indented block comment of its own."""
    body = textwrap.wrap(text, width=width - len(indent.expandtabs(8)) - 3)
    if len(body) == 1:
        return ["%s/* %s */" % (indent, body[0])]
    lines = ["%s/*" % indent]
    lines.extend("%s * %s" % (indent, line) for line in body)
    lines.append("%s */" % indent)
    return lines


def wrap_comment(text, indent="", width=78):
    """Wrap prose into ' * ' comment lines, continuations indented."""
    first = " * " + indent
    rest = " * " + indent + "  "
    return textwrap.wrap(text, width=width, initial_indent=first,
                         subsequent_indent=rest) or [" *"]


def guard_text(guard):
    parts = []
    for g in guard:
        if g["kind"] == "if" and g["sense"] == "else":
            parts.append("!(%s)" % g["cond"])
        elif g["kind"] == "if":
            parts.append(g["cond"])
        else:
            parts.append("%s (%s)" % (g["kind"], g["cond"]))
    return " && ".join(parts)


BANNER = """\
/* SPDX-License-Identifier: GPL-2.0 */
/*
 * Copyright (C) 2010-2016 Freescale Semiconductor, Inc.
 *
 * Copyright 2017 NXP
 *
 * Based on STMP378X PxP driver
 * Copyright 2008-2009 Embedded Alley Solutions, Inc All Rights Reserved.
 *
 * PXP WFE register tables for the i.MX6SLL, which the vendor driver treats as
 * PXP_V3P. GENERATED FILE, DO NOT EDIT. Every value below is the vendor's own
 * expression compiled against the vendor's own register header; nothing here
 * was typed or evaluated by hand.
 *
 * Generated by %(tool)s from
 *   %(source_path)s  md5 %(source_md5)s
 *   %(header_path)s  md5 %(header_md5)s
 *
 * The vendor sources are GPL-2.0, so these tables are too. What they are and
 * what they deliberately do NOT decode: tools/pxp-tables/README.md.
 *
 * To regenerate: ./tools/pxp-tables/regen.sh
 */
"""


def emit_header(data):
    src = data["source"]
    hdr = data["header"]
    out = []
    out.append(BANNER % {
        "tool": data["tool"],
        "source_path": src["path"], "source_md5": src["md5"],
        "header_path": hdr["path"], "header_md5": hdr["md5"],
    })
    out.append("#ifndef __PXP_WFE_V3P_TABLES_H")
    out.append("#define __PXP_WFE_V3P_TABLES_H")
    out.append("")
    out.append("/*")
    out.append(" * Conditional compilation, as this tool resolved it:")
    for name, info in data["conditionals"].items():
        out.extend(wrap_comment(
            "%s: %s, %s" % (name,
                            "defined" if info["defined"] else "not defined",
                            info["why"]),
            indent="  "))
    out.append(" *")
    out.extend(wrap_comment(
        "Write accessors found in the extracted functions: %s"
        % ", ".join(data["write_accessors"])))
    out.extend(wrap_comment(
        "Read accessors found: %s" % ", ".join(data["read_accessors"])))
    out.extend(wrap_comment(
        "Register bases the vendor writes through: %s. Both name the same "
        "mapping of the PXP block." % ", ".join(data["register_bases"])))
    out.append(" */")
    out.append("")
    out.append("/* One unconditional register write with a compile-time"
               " constant value. */")
    out.append("struct epdc_pxp_write {")
    out.append("\tu16 off;")
    out.append("\tu32 val;")
    out.append("};")
    out.append("")
    out.append("/* One register write whose value the driver has to supply"
               " per update. */")
    out.append("struct epdc_pxp_slot {")
    out.append("\tu16 off;")
    out.append("\tconst char *expr;")
    out.append("};")
    out.append("")
    out.append("/* One register read the vendor makes, in source order. */")
    out.append("struct epdc_pxp_read {")
    out.append("\tu16 off;")
    out.append("\tconst char *expr;")
    out.append("};")
    out.append("")

    for fn in data["functions"]:
        out.extend(emit_function(fn))

    out.append(
        "/* Per-function counts. seq numbers in the comments above are the "
        "index of")
    out.append(
        " * the write in the function's own source order, so a replay can put "
        "the")
    out.append(" * slots back where the vendor puts them.")
    out.append(" */")
    for fn in data["functions"]:
        upper = fn["name"].upper()
        c = fn["counts"]
        out.append("#define %s_N_WRITES\t\t%d" % (upper, c["writes"]))
        out.append("#define %s_N_CONST\t\t%d" % (upper, c["const"]))
        out.append("#define %s_N_CONST_GUARDED\t%d" % (upper,
                                                       c["const_guarded"]))
        out.append("#define %s_N_SLOTS\t\t%d" % (upper, c["slots"]))
        out.append("#define %s_N_READS\t\t%d" % (upper, c["reads"]))
    out.append("")
    out.append("#endif /* __PXP_WFE_V3P_TABLES_H */")
    return "\n".join(out) + "\n"


def emit_function(fn):
    out = []
    name = fn["name"]
    c = fn["counts"]
    out.append("/*"
               " ---------------------------------------------------------")
    out.append(" * %s (%s:%d)" % (name, VENDOR_DIR + "/" + SOURCE_BASENAME,
                                  fn["line"]))
    out.append(" *")
    out.extend(wrap_comment(fn["why"]))
    out.append(" *")
    out.append(" * %d %s: %d constant, %d constant but guarded, %d "
               "per-update. %d %s."
               % (c["writes"], plural(c["writes"], "write"), c["const"],
                  c["const_guarded"], c["slots"], c["reads"],
                  plural(c["reads"], "read")))
    for call in fn["calls"]:
        guard = guard_text(call["guard"])
        out.extend(wrap_comment(
            "Also calls %s() at :%d%s, which writes registers of its own."
            % (call["callee"], call["line"],
               " when %s" % guard if guard else "")))
    out.append(" */")
    out.append("")

    consts = [w for w in fn["writes"] if w["kind"] == "const"]
    if consts:
        out.append("static const struct epdc_pxp_write %s[] = {" % name)
        for w in consts:
            out.append("\t{ 0x%04x, 0x%08x },\t/* seq %d, :%d %s */"
                       % (w["off"], w["val"], w["seq"], w["line"], w["reg"]))
        out.append("};")
        out.append("")

    others = [w for w in fn["writes"] if w["kind"] != "const"]
    if others:
        out.append("static const struct epdc_pxp_slot %s_slots[] = {" % name)
        for w in others:
            out.append("\t/*")
            out.append("\t * seq %d, :%d %s" % (w["seq"], w["line"], w["reg"]))
            if w["disp"]:
                out.append("\t * offset is %s + 0x%x" % (w["reg"], w["disp"]))
            guard = guard_text(w["guard"])
            if guard:
                out.extend(wrap_inner("written only when: %s" % guard))
            if w["kind"] == "loop":
                out.append("\t * inside a loop, so this is one iteration")
            if w["constant_expression"]:
                out.append("\t * the expression is constant and compiles to "
                           "0x%08x" % w["val"])
            out.extend(wrap_inner(
                "depends on: %s"
                % (", ".join(w["deps"]) if w["deps"] else "nothing")))
            out.append("\t * as written:")
            for line in w["expr_lines"]:
                out.append("\t *   %s" % csafe(line))
            out.append("\t */")
            emit_slot_entry(out, w["off"], w["expr"])
        out.append("};")
        out.append("")

    if fn["reads"]:
        out.append("static const struct epdc_pxp_read %s_reads[] = {" % name)
        for r in fn["reads"]:
            guard = guard_text(r["guard"])
            note = ", read only when %s" % csafe(guard) if guard else ""
            if r["nested_in_write"]:
                note += ", inside the value expression of a write above"
            out.extend(wrap_comment_block(
                "seq %d, :%d %s%s" % (r["seq"], r["line"], r["reg"], note),
                "\t"))
            emit_slot_entry(out, r["off"], r["expr"])
        out.append("};")
        out.append("")

    return out


# ---------------------------------------------------------------------------


def main(argv):
    ap = argparse.ArgumentParser(description=__doc__)
    ap.add_argument("--source", required=True,
                    help="path to the vendor %s" % SOURCE_BASENAME)
    ap.add_argument("--header", required=True,
                    help="path to the vendor %s" % HEADER_BASENAME)
    ap.add_argument("--out-dir", required=True,
                    help="directory to write the header and the JSON into")
    ap.add_argument("--cc", default=os.environ.get("CC", "gcc"),
                    help="host C compiler used to evaluate the expressions")
    args = ap.parse_args(argv[1:])

    for path, want in ((args.source, SOURCE_BASENAME),
                       (args.header, HEADER_BASENAME)):
        if os.path.basename(path) != want:
            die("%s is not named %s" % (path, want))
        if not os.path.isfile(path):
            die("no such file: %s" % path)

    data = extract(args.source, args.header, args.cc)

    os.makedirs(args.out_dir, exist_ok=True)
    header_out = os.path.join(args.out_dir, "pxp_wfe_v3p_tables.h")
    json_out = os.path.join(args.out_dir, "pxp_wfe_v3p_tables.json")

    text = emit_header(data)
    # House style: no em-dashes anywhere. Spelled as an escape so this file can
    # say what it forbids without containing one.
    if "\u2014" in text:
        die("an em-dash reached the generated header")
    with open(header_out, "w", encoding="utf-8", newline="\n") as fh:
        fh.write(text)
    with open(json_out, "w", encoding="utf-8", newline="\n") as fh:
        json.dump(data, fh, indent=2, ensure_ascii=True)
        fh.write("\n")

    total = sum(f["counts"]["writes"] for f in data["functions"])
    sys.stderr.write("pxp-tables: %d functions, %d writes\n"
                     % (len(data["functions"]), total))
    for fn in data["functions"]:
        c = fn["counts"]
        sys.stderr.write(
            "  %-32s %3d writes = %3d const + %d guarded const + %d slots"
            " + %d in loops, %d reads\n"
            % (fn["name"], c["writes"], c["const"], c["const_guarded"],
               c["slots"], c["loops"], c["reads"]))
    sys.stderr.write("pxp-tables: wrote %s and %s\n" % (header_out, json_out))
    return 0


if __name__ == "__main__":
    try:
        sys.exit(main(sys.argv))
    except Fail as exc:
        sys.stderr.write("pxp-tables: error: %s\n" % exc)
        sys.exit(1)
