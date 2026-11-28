#!/usr/bin/env python3
"""extract.py FILE MODNAME [--remove] -> prints the body of `mod MODNAME { ... }` (cfg(test) block)
With --remove, rewrites FILE without the block (and its preceding #[cfg(test)] / attrs / doc lines)."""
import sys,re
path, name = sys.argv[1], sys.argv[2]
src = open(path).read()
m = re.search(r'^([ \t]*)mod '+re.escape(name)+r'\s*\{', src, re.M)
if not m: sys.exit("no mod")
i = m.end(); depth = 1
# naive brace matcher that skips strings, raw strings, chars and comments
n=len(src)
while i<n and depth:
    c=src[i]
    if src.startswith('//',i):
        i=src.index('\n',i); continue
    if src.startswith('/*',i):
        i=src.index('*/',i)+2; continue
    rm = re.match(r'b?r(#*)"', src[i:i+10])
    if rm and (i==0 or not (src[i-1].isalnum() or src[i-1]=='_')):
        close='"'+rm.group(1); i=src.index(close, i+rm.end())+len(close); continue
    if c=='"' or (c=='b' and src[i+1:i+2]=='"' and not (src[i-1].isalnum() or src[i-1]=='_')):
        if c=='b': i+=1
        i+=1
        while src[i]!='"':
            i+= 2 if src[i]=='\\' else 1
        i+=1; continue
    if c=="'":
        cm=re.match(r"'(\\.[^']*|[^\\'])'", src[i:i+12])
        if cm: i+=cm.end(); continue
    if c=='{': depth+=1
    elif c=='}': depth-=1
    i+=1
body = src[m.end():i-1]
start = m.start()
# walk back over attribute/doc lines
lines_before = src[:start].split('\n')
k=len(lines_before)-1
while k>0 and re.match(r'\s*(#\[|///|//!)', lines_before[k-1]): k-=1
start2 = len('\n'.join(lines_before[:k])) + (1 if k>0 else 0)
if '--remove' in sys.argv:
    rest = src[:start2].rstrip('\n') + '\n\n' + src[i:].lstrip('\n')
    open(path,'w').write(rest if rest.endswith('\n') else rest+'\n')
else:
    print(body)
