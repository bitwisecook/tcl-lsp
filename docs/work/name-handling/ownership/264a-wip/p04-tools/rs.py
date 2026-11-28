import re

def skip_ws_comments(s, i):
    n = len(s)
    while i < n:
        if s[i].isspace(): i += 1
        elif s.startswith('//', i):
            j = s.find('\n', i); i = n if j < 0 else j + 1
        elif s.startswith('/*', i):
            d = 1; i += 2
            while i < n and d:
                if s.startswith('/*', i): d += 1; i += 2
                elif s.startswith('*/', i): d -= 1; i += 2
                else: i += 1
        else: break
    return i

def skip_lit(s, i):
    """If s[i] starts a string/char/raw literal, return index after; else None."""
    n = len(s)
    c = s[i]
    # raw string
    m = re.match(r'b?r(#*)"', s[i:i+40])
    if m and (i == 0 or not (s[i-1].isalnum() or s[i-1] == '_')):
        h = m.group(1); end = '"' + h
        j = s.find(end, i + m.end())
        return n if j < 0 else j + len(end)
    if c == '"' or (c == 'b' and s.startswith('b"', i) and (i == 0 or not (s[i-1].isalnum() or s[i-1]=='_'))):
        j = i + (2 if c == 'b' else 1)
        while j < n:
            if s[j] == '\\': j += 2
            elif s[j] == '"': return j + 1
            else: j += 1
        return n
    if c == "'" or (c == 'b' and s.startswith("b'", i) and (i == 0 or not (s[i-1].isalnum() or s[i-1]=='_'))):
        k = i + (2 if c == 'b' else 1)
        if k < n and s[k] == '\\':
            j = s.find("'", k + 2)
            return j + 1
        if k + 1 < n and s[k + 1] == "'" :
            return k + 2
        # char may be multibyte: python str is unicode so single char covers
        return None  # lifetime
    return None

def items(s, start=0, end=None):
    """Split s[start:end] into top-level chunks (leading trivia + item). Returns list of (a,b)."""
    if end is None: end = len(s)
    out = []; i = start; chunk_start = start
    depth = 0; seen_item_token = False
    n = end
    while i < n:
        if depth == 0 and not seen_item_token:
            j = skip_ws_comments(s, i)
            if j > i: i = j; continue
        c = s[i]
        if s.startswith('//', i) or s.startswith('/*', i):
            i = skip_ws_comments(s, i); continue
        lit = skip_lit(s, i)
        if lit is not None:
            i = lit; seen_item_token = True; continue
        if c == '#' and depth == 0 and not seen_item_token:
            # attribute: skip to matching ]
            j = s.find('[', i); d = 0
            while j < n:
                if s[j] == '[': d += 1
                elif s[j] == ']':
                    d -= 1
                    if d == 0: break
                elif s[j] == '"':
                    j = skip_lit(s, j) - 1
                j += 1
            i = j + 1; continue
        seen_item_token = True
        if c in '{([':
            depth += 1
        elif c in '})]':
            depth -= 1
            if depth == 0 and c == '}':
                # item end unless followed by ; (const struct literal) or `else`
                k = skip_ws_comments(s, i + 1)
                head = s[chunk_start:i]
                if k < n and s[k] == ';' :
                    i = k + 1
                else:
                    i += 1
                out.append((chunk_start, i)); chunk_start = i; seen_item_token = False
                continue
        elif c == ';' and depth == 0:
            i += 1
            out.append((chunk_start, i)); chunk_start = i; seen_item_token = False
            continue
        i += 1
    return out
