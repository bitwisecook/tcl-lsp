#!/usr/bin/env python3
"""rmdead.py BUILD : remove items reported 'never used'/'never constructed' (any indentation) in rust/tcl-vm/src."""
import re,sys,collections
sys.path.insert(0,__import__('os').path.dirname(__file__))
lines=open(sys.argv[1]).read().splitlines()
hits=collections.defaultdict(set);cur=None
for l in lines:
    if l.startswith('warning') and ('never used' in l or 'never constructed' in l or 'never read' in l and 'field' not in l): cur=l; continue
    if l.startswith(('warning','error')): cur=None; continue
    m=re.match(r'\s*--> (rust/tcl-vm/src/[^:]+):(\d+):',l)
    if m and cur: hits[m.group(1)].add(int(m.group(2))); cur=None
def end_of(src,i):
    # src: full text, i: index of item start line; find end of item by braces/semicolon
    depth=0; j=i; started=False
    while j<len(src):
        c=src[j]
        if src.startswith('//',j): j=src.index('\n',j); continue
        if c=='"':
            j+=1
            while src[j]!='"': j+=2 if src[j]=='\\' else 1
        elif c=="'" and re.match(r"'(\\.|[^\\'])'",src[j:j+4]): j+=len(re.match(r"'(\\.|[^\\'])'",src[j:j+4]).group(0)); continue
        elif c in '{([': depth+=1; started=True
        elif c in '})]':
            depth-=1
            if depth==0 and c=='}' and started and src[j+1:j+2] in ('\n',''): return j+1
        elif c==';' and depth==0: return j+1
        j+=1
    return j
for f,lns in hits.items():
    p='/home/user/tcl-lsp/'+f; text=open(p).read(); L=text.split('\n')
    spans=[]
    for ln in lns:
        a=ln-1
        while a>0 and re.match(r'\s*(#\[|///)',L[a-1]): a-=1
        start=sum(len(x)+1 for x in L[:a]); item=sum(len(x)+1 for x in L[:ln-1])
        e=end_of(text,item)
        if text[e:e+1]=='\n': e+=1
        spans.append((start,e))
    for s,e in sorted(spans,reverse=True):
        text=text[:s]+text[e:]
    open(p,'w').write(text); print(f,len(spans))
