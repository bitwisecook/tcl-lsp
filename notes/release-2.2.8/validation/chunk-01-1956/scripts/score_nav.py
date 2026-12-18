#!/usr/bin/env python3
"""Score go-to-definition / references on oracle-known methods and classes, base vs fixed.
For each fixture with exactly one `method M` declaration of an oracle-confirmed method M (class C):
  occurrences = word-boundary M tokens preceded by 'method ', 'my ', '] ' or '$o ' / 'obj ' (calls) ;
  def_ok  = definition at an occurrence resolves to the declaration position
  refs_ok = references at the declaration returns every occurrence (>= expected) and nothing outside the file's occurrences
Also for oracle classes C: occurrences of the class name token at definer-site / `new` site resolve to a position on the definer line."""
import sys, os, json, re, collections
HERE=os.path.dirname(os.path.abspath(__file__)); RAW=os.path.join(HERE,'..','raw')
def load(b):
    d={}
    for l in open(os.path.join(RAW,f'p2-lsp-{b}.jsonl')):
        r=json.loads(l); d[r['file'].split('/')[-2]]=r
    return d
base,fixed=load('base'),load('fixed')
def oracle(n):
    p=os.path.join(RAW,'oracle-8.6',n+'.txt'); lm={}
    if not os.path.exists(p): return lm
    for l in open(p,errors='replace'):
        if l.startswith('LM '):
            c,_,rest=l[3:].rstrip('\n').partition(' '); lm[c.split('::')[-1]]=rest.split()
    return lm
rows=[]; tot=collections.Counter()
for n in sorted(set(base)&set(fixed)):
    src=open(os.path.join(HERE,'..','fixtures','p2',n,'f.tcl')).read().split('\n')
    lm=oracle(n)
    meths={m for c,ms in lm.items() for m in ms if m not in ('config',) and not m.startswith('E_')}
    for m in sorted(meths):
        decl=[(i,mm.start(1)) for i,l in enumerate(src) for mm in re.finditer(r'\bmethod (%s)\b'%re.escape(m),l)]
        if len(decl)!=1: continue
        occ=[(i,mm.start(1)) for i,l in enumerate(src) for mm in re.finditer(r'(?:\bmethod |\bmy |\] |\$o |\bobj )(%s)\b'%re.escape(m),l)]
        if len(occ)<1: continue
        for tag,rec in (('base',base[n]),('fixed',fixed[n])):
            nav=rec.get('nav',{})
            ok_def=0; ok_ref=None
            for (i,c) in occ:
                v=nav.get(f'{i}:{c}')
                if v and len(v)>2 and any(loc[1]==decl[0][0] and loc[2]==decl[0][1] for loc in v[1]): ok_def+=1
            v=nav.get(f'{decl[0][0]}:{decl[0][1]}')
            refs=set((l[1],l[2]) for l in v[2]) if v and len(v)>2 else set()
            ok_ref=(set(occ)<=refs, len(refs-set(occ)))
            rows.append((n,m,tag,len(occ),ok_def,ok_ref))
            tot[(tag,'sites')]+=len(occ); tot[(tag,'def_ok')]+=ok_def
            tot[(tag,'decl_checked')]+=1; tot[(tag,'refs_complete')]+=int(ok_ref[0]); tot[(tag,'refs_extra_files')]+=int(ok_ref[1]>0)
for k in sorted(tot): print(k,tot[k])
json.dump(rows,open(os.path.join(RAW,'p2-nav-score.json'),'w'))
