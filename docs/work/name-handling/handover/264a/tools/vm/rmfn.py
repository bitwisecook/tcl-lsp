#!/usr/bin/env python3
"""rmfn.py FILE NAME... : remove `fn NAME` items (with preceding attrs/doc/comment lines) from FILE."""
import sys,re
path=sys.argv[1]; src=open(path).read()
def match_brace(src,i):
    depth=1;n=len(src)
    while i<n and depth:
        c=src[i]
        if src.startswith('//',i): i=src.index('\n',i); continue
        if src.startswith('/*',i): i=src.index('*/',i)+2; continue
        rm=re.match(r'b?r(#*)"',src[i:i+10])
        if rm and not (src[i-1].isalnum() or src[i-1]=='_'):
            close='"'+rm.group(1); i=src.index(close,i+rm.end())+len(close); continue
        if c=='"' or (c=='b' and src[i+1:i+2]=='"' and not (src[i-1].isalnum() or src[i-1]=='_')):
            if c=='b': i+=1
            i+=1
            while src[i]!='"': i+=2 if src[i]=='\\' else 1
            i+=1; continue
        if c=="'":
            cm=re.match(r"'(\\.[^']*|[^\\'])'",src[i:i+12])
            if cm: i+=cm.end(); continue
        if c=='{': depth+=1
        elif c=='}': depth-=1
        i+=1
    return i
for name in sys.argv[2:]:
    m=re.search(r'^[ \t]*(pub(\([^)]*\))? )?fn '+re.escape(name)+r'\b[^{;]*\{',src,re.M)
    if not m: print("missing",name,file=sys.stderr); continue
    end=match_brace(src,m.end())
    lines=src[:m.start()].split('\n')
    k=len(lines)-1
    while k>0 and re.match(r'\s*(#\[|///|//)',lines[k-1]): k-=1
    start='\n'.join(lines[:k]); start = start + '\n' if k>0 else ''
    rest=src[end:]
    if rest.startswith('\n'): rest=rest[1:]
    # collapse blank lines
    src=start.rstrip('\n')+'\n'+('\n' if rest.strip() and not rest.lstrip('\n').startswith('}') else '')+rest.lstrip('\n')
open(path,'w').write(src)
