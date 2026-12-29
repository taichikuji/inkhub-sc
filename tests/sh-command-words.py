#!/usr/bin/env python3
"""
sh-command-words.py - list the commands a POSIX shell script actually runs.

Written for one job: proving that stage 2 of installer/flash-rootfs.sh runs
nothing that lives outside its tmpfs staging directory. Stage 2 overwrites the
partition its own PATH points at, so any command word it resolves the ordinary
way is a command that stops existing halfway through the flash. On the second
field flash that is exactly what happened: the dd completed, and then
"tr: not found", "wc: not found", "cut: not found" and "sha256sum: not found"
killed the script before it could verify the write or reboot the device.

This is a lint, not a shell. It tokenises far enough to know where a command
word can appear - the start of a line, after ; & | && || ( ) { } newline,
inside $( ) and backticks, after if/then/elif/else/do/while/until/! - and it
understands the two constructs that would otherwise flood the output with
noise, "case" and "for". Heredoc bodies and arithmetic expansions are skipped,
quotes and comments are respected.

Anything seen in command position that it cannot classify is REPORTED under
--show ignored rather than dropped, so a construct it does not understand fails
the lint loudly instead of hiding a command from it.

usage:
  sh-command-words.py [options] FILE [FILE...]

    --root FUNC             start from this function (repeatable)
    --root-all FILE         start from every function defined in FILE
    --root-toplevel FILE    start from FILE's top level statements
    --stop-at FUNC          when collecting a top level, stop after the line
                            that calls FUNC (that is where stage 2 exits)
    --show WHAT             commands (default) - external command names
                            ignored  - command position words not understood
                            absolute - command words given as a path
                            calls    - the reachable function names
                            defined  - every function defined in the files

With no --root* option every function and every top level is a root.
Output is one item per line, sorted, so it can be diffed and grepped.
"""

import argparse
import re
import sys

NAME_RE = re.compile(r"^[A-Za-z_][A-Za-z0-9_.+-]*$")
ASSIGN_RE = re.compile(r"^[A-Za-z_][A-Za-z0-9_]*(\[[^]]*\])?=")

# Words that are shell syntax rather than a command.
KEYWORDS = {
    "if", "then", "elif", "else", "fi",
    "while", "until", "do", "done",
    "case", "in", "esac",
    "for", "select",
    "function", "time", "!", "{", "}", "(", ")",
}

# Command position survives these; after the rest it does not.
KEEPS_COMMAND_POSITION = {"if", "then", "elif", "else", "while", "until", "do",
                          "!", "time", "{", "("}

OPERATORS = (";;", "||", "&&", "|", "&", ";", "(", ")", "\n")

# Characters that end an unquoted word.
WORD_BREAK = set(" \t\n;|&()<>")


class Token:
    __slots__ = ("kind", "text", "line", "nested")

    def __init__(self, kind, text, line, nested=None):
        self.kind = kind          # "word", "op" or "nested"
        self.text = text
        self.line = line
        self.nested = nested      # list[Token] for "nested"

    def __repr__(self):  # pragma: no cover - debugging aid
        return "%s(%r)" % (self.kind, self.text)


def tokenize(src, first_line=1):
    """Turn shell source into words, operators and nested command streams."""
    tokens = []
    i = 0
    n = len(src)
    line = first_line
    pending_heredocs = []

    def scan_balanced(start, opener, closer):
        """Index just past the closer matching src[start] == opener."""
        depth = 0
        j = start
        while j < n:
            c = src[j]
            if c == "\\":
                j += 2
                continue
            if c in "'\"":
                j = scan_quote(j)
                continue
            if c == opener:
                depth += 1
            elif c == closer:
                depth -= 1
                if depth == 0:
                    return j + 1
            j += 1
        return n

    def scan_quote(start):
        """Index just past the string that opens at src[start]."""
        q = src[start]
        j = start + 1
        while j < n:
            if src[j] == "\\" and q == '"':
                j += 2
                continue
            if src[j] == q:
                return j + 1
            j += 1
        return n

    def scan_dquote(start):
        """Index just past a double quoted string, and what it expands.

        Command substitution inside double quotes still runs commands, and
        "$(sha256sum ...)" is exactly the shape the field failure took, so the
        contents have to be walked rather than skipped as opaque text.
        """
        inner_tokens = []
        j = start + 1
        while j < n:
            if src[j] == "\\":
                j += 2
                continue
            if src[j] == '"':
                j += 1
                break
            if src.startswith("$((", j):
                end = scan_balanced(j + 1, "(", ")")
                if end < n and src[end] == ")":
                    end += 1
                j = end
                continue
            if src.startswith("$(", j):
                end = scan_balanced(j + 1, "(", ")")
                inner = src[j + 2:end - 1]
                inner_tokens.append(
                    Token("nested", inner, line,
                          tokenize(inner, line + src.count("\n", start, j))))
                j = end
                continue
            if src[j] == "`":
                end = src.find("`", j + 1)
                end = n if end == -1 else end + 1
                inner = src[j + 1:end - 1]
                inner_tokens.append(
                    Token("nested", inner, line,
                          tokenize(inner, line + src.count("\n", start, j))))
                j = end
                continue
            j += 1
        return j, inner_tokens

    while i < n:
        c = src[i]

        if c == "\n":
            tokens.append(Token("op", "\n", line))
            i += 1
            line += 1
            # A heredoc body starts on the line after its operator.
            while pending_heredocs:
                delim = pending_heredocs.pop(0)
                while i < n:
                    end = src.find("\n", i)
                    if end == -1:
                        end = n
                    if src[i:end].strip() == delim:
                        i = end + 1 if end < n else n
                        line += 1
                        break
                    i = end + 1 if end < n else n
                    line += 1
            continue

        if c in " \t":
            i += 1
            continue

        if c == "\\" and i + 1 < n and src[i + 1] == "\n":
            i += 2
            line += 1
            continue

        if c == "#":
            end = src.find("\n", i)
            i = n if end == -1 else end
            continue

        if src.startswith("<<", i):
            j = i + 2
            if j < n and src[j] == "-":
                j += 1
            while j < n and src[j] in " \t":
                j += 1
            k = j
            while k < n and src[k] not in WORD_BREAK:
                k += 1
            pending_heredocs.append(src[j:k].strip("'\""))
            i = k
            continue

        if c in "<>":
            # A redirection and its target are not a command.
            j = i + 1
            while j < n and src[j] in "<>&":
                j += 1
            while j < n and src[j] in " \t":
                j += 1
            k = j
            while k < n and src[k] not in WORD_BREAK:
                if src[k] in "'\"":
                    k = scan_quote(k)
                    continue
                k += 1
            i = k
            continue

        matched_op = None
        for op in OPERATORS:
            if src.startswith(op, i):
                matched_op = op
                break
        if matched_op:
            tokens.append(Token("op", matched_op, line))
            i += len(matched_op)
            continue

        # A word, possibly carrying quotes and expansions.
        start = i
        word = []
        nested = []
        while i < n and src[i] not in WORD_BREAK:
            ch = src[i]
            if ch == "\\":
                word.append(src[i:i + 2])
                i += 2
                continue
            if ch == '"':
                end, inner_tokens = scan_dquote(i)
                word.append(src[i:end])
                nested.extend(inner_tokens)
                line += src.count("\n", i, end)
                i = end
                continue
            if ch == "'":
                end = scan_quote(i)
                word.append(src[i:end])
                line += src.count("\n", i, end)
                i = end
                continue
            if src.startswith("$((", i):
                end = scan_balanced(i + 1, "(", ")")
                # $(( )) closes with two parens; scan_balanced ate the inner one.
                if end < n and src[end] == ")":
                    end += 1
                word.append(src[i:end])
                line += src.count("\n", i, end)
                i = end
                continue
            if src.startswith("$(", i):
                end = scan_balanced(i + 1, "(", ")")
                inner = src[i + 2:end - 1]
                nested.append(Token("nested", inner, line,
                                    tokenize(inner, line)))
                word.append(src[i:end])
                line += src.count("\n", i, end)
                i = end
                continue
            if src.startswith("${", i):
                end = scan_balanced(i + 1, "{", "}")
                word.append(src[i:end])
                i = end
                continue
            if ch == "`":
                end = src.find("`", i + 1)
                end = n if end == -1 else end + 1
                inner = src[i + 1:end - 1]
                nested.append(Token("nested", inner, line,
                                    tokenize(inner, line)))
                word.append(src[i:end])
                line += src.count("\n", i, end)
                i = end
                continue
            word.append(ch)
            i += 1

        if i == start:  # nothing consumed, do not spin
            i += 1
            continue
        tokens.append(Token("word", "".join(word), line))
        tokens.extend(nested)

    return tokens


class Script:
    """One shell file, split into its functions and its top level."""

    def __init__(self, path):
        self.path = path
        with open(path, "r", encoding="utf-8") as fh:
            self.src = fh.read()
        self.tokens = tokenize(self.src)
        self.functions = {}     # name -> dict(commands, calls, ignored, absolute)
        self.toplevel = []      # list of (line, kind, word)
        self.defined_order = []
        self._walk()

    # -- collection -------------------------------------------------------
    def _bucket(self, stack):
        if stack:
            return self.functions[stack[-1]]
        return None

    def _record(self, stack, kind, word, line):
        bucket = self._bucket(stack)
        if bucket is None:
            self.toplevel.append((line, kind, word))
        else:
            bucket[kind].append(word)

    def _walk(self):
        self._walk_tokens(self.tokens, [], top=True)

    def _walk_tokens(self, tokens, stack, top=False):
        cmd_pos = True
        # case handling: stack of "subject", "pattern" or "body"
        case_modes = []
        for_mode = False
        # Everything between "[" and "]" is an argument to test, including the
        # "!" that would otherwise read as pipeline negation.
        test_mode = None
        depth_stack = []        # brace depth per open function definition
        idx = 0
        while idx < len(tokens):
            tok = tokens[idx]
            idx += 1

            if tok.kind == "nested":
                self._walk_tokens(tok.nested, stack)
                continue

            if tok.kind == "op":
                if test_mode:
                    continue
                text = tok.text
                if text == ";;":
                    if case_modes and case_modes[-1] == "body":
                        case_modes[-1] = "pattern"
                    cmd_pos = True
                elif text == ")":
                    if case_modes and case_modes[-1] == "pattern":
                        case_modes[-1] = "body"
                    cmd_pos = True
                elif text in (";", "&", "|", "||", "&&", "\n", "("):
                    if text == "\n" and for_mode:
                        for_mode = False
                    cmd_pos = True
                continue

            word = tok.text

            if test_mode:
                if word == test_mode:
                    test_mode = None
                continue

            # Braces and "!" arrive as ordinary words; treat them as syntax.
            if word in ("{", "}", "!"):
                if word == "{" and depth_stack:
                    depth_stack[-1] += 1
                elif word == "}" and depth_stack:
                    depth_stack[-1] -= 1
                    if depth_stack[-1] == 0:
                        depth_stack.pop()
                        stack.pop()
                cmd_pos = True
                continue

            if case_modes and case_modes[-1] == "subject":
                if word == "in":
                    case_modes[-1] = "pattern"
                continue
            if case_modes and case_modes[-1] == "pattern":
                if word == "esac":       # an empty case
                    case_modes.pop()
                    cmd_pos = False
                continue

            if for_mode:
                if word == "do":
                    for_mode = False
                    cmd_pos = True
                continue

            if not cmd_pos:
                continue

            # A function definition: NAME ( ) { ... }
            if (NAME_RE.match(word) and idx + 1 < len(tokens)
                    and tokens[idx].kind == "op" and tokens[idx].text == "("
                    and tokens[idx + 1].kind == "op"
                    and tokens[idx + 1].text == ")"):
                self.functions.setdefault(
                    word, {"commands": [], "calls": [], "ignored": [],
                           "absolute": [], "line": tok.line})
                self.defined_order.append(word)
                stack.append(word)
                depth_stack.append(0)
                idx += 2
                cmd_pos = True
                continue

            if word == "case":
                case_modes.append("subject")
                cmd_pos = False
                continue
            if word == "esac":
                if case_modes:
                    case_modes.pop()
                cmd_pos = False
                continue
            if word in ("for", "select"):
                for_mode = True
                cmd_pos = False
                continue
            if word in KEYWORDS:
                cmd_pos = word in KEEPS_COMMAND_POSITION
                continue

            if ASSIGN_RE.match(word):
                # A prefix assignment. The command word, if any, is next.
                continue

            cmd_pos = False
            if word == "[":
                test_mode = "]"
            elif word == "[[":
                test_mode = "]]"
            self._classify(stack, word, tok.line)

    def _classify(self, stack, word, line):
        if NAME_RE.match(word) or word in (":", ".", "[", "[["):
            self._record(stack, "commands", word, line)
            return
        stripped = word.lstrip('"')
        if stripped.startswith("${STAGE_DIR}") or stripped.startswith("$STAGE_DIR"):
            self._record(stack, "absolute", word, line)
            return
        if stripped.startswith("/"):
            self._record(stack, "absolute", word, line)
            return
        self._record(stack, "ignored", word, line)


def collect(scripts, roots, toplevels, stop_at):
    """Everything reachable from the roots, across all the scripts."""
    functions = {}
    for s in scripts:
        for name, body in s.functions.items():
            functions.setdefault(name, []).append(body)

    found = {"commands": set(), "ignored": set(), "absolute": set()}
    reached = set()

    def visit(name):
        if name in reached or name not in functions:
            return
        reached.add(name)
        for body in functions[name]:
            for kind in found:
                found[kind].update(body[kind])
            for word in body["commands"]:
                if word in functions:
                    visit(word)

    for script in toplevels:
        limit = None
        if stop_at:
            for line, kind, word in script.toplevel:
                if kind == "commands" and word == stop_at:
                    limit = line
                    break
        for line, kind, word in script.toplevel:
            if limit is not None and line > limit:
                continue
            found[kind].add(word)
            if kind == "commands" and word in functions:
                visit(word)

    for name in roots:
        visit(name)

    return found, reached, functions


def main(argv=None):
    ap = argparse.ArgumentParser(add_help=False)
    ap.add_argument("files", nargs="+")
    ap.add_argument("--root", action="append", default=[])
    ap.add_argument("--root-all", action="append", default=[])
    ap.add_argument("--root-toplevel", action="append", default=[])
    ap.add_argument("--stop-at", default=None)
    ap.add_argument("--show", default="commands",
                    choices=["commands", "ignored", "absolute", "calls",
                             "defined"])
    ap.add_argument("-h", "--help", action="store_true")
    args = ap.parse_args(argv)
    if args.help:
        sys.stdout.write(__doc__)
        return 0

    scripts = [Script(p) for p in args.files]
    by_path = {s.path: s for s in scripts}

    roots = list(args.root)
    for path in args.root_all:
        if path not in by_path:
            sys.stderr.write("sh-command-words: %s is not one of the files\n" % path)
            return 2
        roots.extend(by_path[path].functions)
    toplevels = []
    for path in args.root_toplevel:
        if path not in by_path:
            sys.stderr.write("sh-command-words: %s is not one of the files\n" % path)
            return 2
        toplevels.append(by_path[path])

    if not roots and not toplevels:
        for s in scripts:
            roots.extend(s.functions)
            toplevels.append(s)

    found, reached, functions = collect(scripts, roots, toplevels, args.stop_at)

    if args.show == "calls":
        items = sorted(reached)
    elif args.show == "defined":
        items = sorted(functions)
    else:
        items = sorted(w for w in found[args.show] if w not in functions)

    for item in items:
        print(item)
    return 0


if __name__ == "__main__":
    sys.exit(main())
