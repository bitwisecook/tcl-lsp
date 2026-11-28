"""Replace or delete #[test] fns in a file. usage in python: import retest; retest.apply(path, {name: new_or_None})"""
import re, sys
sys.path.insert(0, __file__.rsplit("/", 1)[0])
import rsitems

def apply(path, changes):
    s = open(path).read()
    for name, new in changes.items():
        m = re.search(r'(?:[ \t]*///[^\n]*\n)*[ \t]*#\[test\]\s*\n\s*fn ' + name + r'\(\)', s)
        assert m, name
        b = s.index('{', m.end())
        e = rsitems.match_brace(s, b)
        if new is None:
            while e < len(s) and s[e] == '\n':
                e += 1
            s = s[:m.start()] + s[e:]
        else:
            s = s[:m.start()] + new.strip('\n') + s[e:]
    open(path, 'w').write(s)
