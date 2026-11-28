"""Minimal Rust item splitter: enough lexing to match braces past strings,
raw strings, chars and comments."""
import re


def skip_ws_comments(s, i):
    n = len(s)
    while i < n:
        if s[i].isspace():
            i += 1
        elif s.startswith("//", i):
            j = s.find("\n", i)
            i = n if j < 0 else j + 1
        elif s.startswith("/*", i):
            i = skip_block_comment(s, i)
        else:
            break
    return i


def skip_block_comment(s, i):
    depth = 0
    n = len(s)
    while i < n:
        if s.startswith("/*", i):
            depth += 1
            i += 2
        elif s.startswith("*/", i):
            depth -= 1
            i += 2
            if depth == 0:
                return i
        else:
            i += 1
    return n


RAW = re.compile(r'b?r(#*)"')


def skip_token(s, i):
    """If s[i:] starts a string/char/comment, return index after it, else None."""
    c = s[i]
    if s.startswith("//", i):
        j = s.find("\n", i)
        return len(s) if j < 0 else j + 1
    if s.startswith("/*", i):
        return skip_block_comment(s, i)
    prev = s[i - 1] if i > 0 else " "
    if c in "rb" and not (prev.isalnum() or prev == "_"):
        m = RAW.match(s, i)
        if m:
            close = '"' + m.group(1)
            j = s.find(close, m.end())
            return j + len(close)
        if c == "b" and i + 1 < len(s) and s[i + 1] in "\"'":
            return skip_token(s, i + 1)
    if c == '"':
        j = i + 1
        while s[j] != '"':
            j += 2 if s[j] == "\\" else 1
        return j + 1
    if c == "'":
        # char literal or lifetime
        if s[i + 1] == "\\":
            j = s.find("'", i + 2)
            # handle '\''
            if s[i + 2] == "'":
                j = s.find("'", i + 3)
            return j + 1
        if i + 2 < len(s) and s[i + 2] == "'":
            return i + 3
        # multibyte char literal
        m = re.match(r"'(.)'", s[i:], re.S)
        if m:
            return i + len(m.group(0))
        return i + 1  # lifetime
    return None


def match_brace(s, i):
    """s[i] == '{'; return index after matching '}'."""
    depth = 0
    n = len(s)
    while i < n:
        t = skip_token(s, i)
        if t is not None:
            i = t
            continue
        c = s[i]
        if c == "{":
            depth += 1
        elif c == "}":
            depth -= 1
            if depth == 0:
                return i + 1
        i += 1
    raise ValueError("unbalanced")


def items(body):
    """Split a module body into top-level items: list of (start, end, text).
    Leading comments/attributes belong to the following item."""
    out = []
    i = 0
    n = len(body)
    while True:
        start = i
        # include leading whitespace/comments in the item
        j = skip_ws_comments(body, i)
        if j >= n:
            if start < n:
                out.append((start, n, body[start:n]))
            break
        # scan to end of item: either ';' at depth 0 or a top-level {...} block
        k = j
        depth_paren = 0
        while k < n:
            t = skip_token(body, k)
            if t is not None:
                k = t
                continue
            c = body[k]
            if c in "([":
                depth_paren += 1
            elif c in ")]":
                depth_paren -= 1
            elif c == ";" and depth_paren == 0:
                k += 1
                break
            elif c == "{" and depth_paren == 0:
                k = match_brace(body, k)
                # attribute-only? attributes use [] so fine. struct Foo {..} or fn {...}
                # `impl X for Y {}` etc. Also handle `= {...};` rare.
                rest = skip_ws_comments(body, k)
                if rest < n and body[rest] == ";":
                    k = rest + 1
                break
            k += 1
        # extend to end of line
        eol = body.find("\n", k)
        if eol >= 0 and body[k:eol].strip() == "":
            k = eol + 1
        out.append((start, k, body[start:k]))
        i = k
    return out


TEST_FN = re.compile(r"#\[test\][\s\S]*?\bfn\s+([A-Za-z0-9_]+)")


def test_name(item_text):
    code = strip_leading_comments(item_text)
    if not code.startswith("#["):
        return None
    if "#[test]" not in code.split("fn ", 1)[0]:
        return None
    m = re.search(r"\bfn\s+([A-Za-z0-9_]+)", code)
    return m.group(1) if m else None


def strip_leading_comments(t):
    j = skip_ws_comments(t, 0)
    return t[j:]


def item_name(item_text):
    code = strip_leading_comments(item_text)
    # strip attributes
    while code.startswith("#"):
        k = code.find("]")
        # nested brackets in attributes
        depth = 0
        for idx, ch in enumerate(code):
            if ch == "[":
                depth += 1
            elif ch == "]":
                depth -= 1
                if depth == 0:
                    k = idx
                    break
        code = code[k + 1 :].lstrip()
    m = re.match(r"(?:pub(?:\([^)]*\))?\s+)?(?:const\s+|static\s+|fn\s+|struct\s+|enum\s+|type\s+|trait\s+|mod\s+|macro_rules!\s*|impl\b|use\b)\s*([A-Za-z0-9_]*)", code)
    if not m:
        return None, code[:30]
    return m.group(0).split()[0], m.group(1)


def find_inline_tests_mod(text, modname="tests"):
    """Return (start, body_start, body_end, end) of `#[cfg(test)] mod <name> { ... }`."""
    m = re.search(r"#\[cfg\(test\)\]\s*\n(?:\s*#\[[^\]]*\]\s*\n)*\s*mod\s+" + modname + r"\s*\{", text)
    if not m:
        return None
    brace = m.end() - 1
    end = match_brace(text, brace)
    return m.start(), brace + 1, end - 1, end
