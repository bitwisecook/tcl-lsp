#!/usr/bin/env python3
"""Remove items cargo JSON (argv[1]) reports as never used (dead_code) in files under argv[2:] prefixes."""
import json, os, sys, re, collections
sys.path.insert(0, os.path.dirname(__file__))
import rsitems
ROOT='/home/user/tcl-lsp/'
pre=sys.argv[2:]
dead=collections.defaultdict(set)
for l in open(sys.argv[1]):
    try: m=json.loads(l)
    except: continue
    if m.get('reason')!='compiler-message': continue
    m=m['message']
    if (m.get('code') or {}).get('code')!='dead_code': continue
    sp=[s for s in m['spans'] if s['is_primary']][0]
    f=os.path.normpath(sp['file_name'])
    if not any(f.startswith(p) for p in pre): continue
    mm=re.search(r"`(\w+)` is never (used|constructed)", m['message'])
    if mm: dead[f].add((mm.group(1), sp['byte_start']))
for f,names in dead.items():
    text=open(ROOT+f).read()
    # find the innermost item containing each byte offset, at any nesting via recursion on mod bodies
    cuts=[]
    def scan(body, base):
        for s,e,t in rsitems.items(body):
            for n,pos in names:
                if base+s<=pos<base+e:
                    k,nm=rsitems.item_name(t)
                    if nm==n and k in ('fn','struct','enum','const','static','type'):
                        cuts.append((base+s,base+e))
                    elif k in ('mod','impl'):
                        i=t.find('{')
                        if i>=0: scan(t[i+1:], base+s+i+1)
    scan(text,0)
    for s,e in sorted(set(cuts), reverse=True):
        text=text[:s]+text[e:]
    open(ROOT+f,'w').write(text)
    print(f, len(set(cuts)), 'of', len(names))
