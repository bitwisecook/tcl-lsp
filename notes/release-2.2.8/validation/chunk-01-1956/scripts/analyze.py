#!/usr/bin/env python3
"""Compare base vs fixed LSP results per fixture, with tclsh oracle. -> raw/p2-results.json, raw/p2-summary.txt"""
import sys, os, json, re, collections
sys.path.insert(0,'/home/user/tcl-lsp/.claude/skills/lsp-client')
import lsp_client as L
HERE=os.path.dirname(os.path.abspath(__file__)); RAW=os.path.join(HERE,'..','raw')
def load(b):
    d={}
    p=os.path.join(RAW,f'p2-lsp-{b}.jsonl')
    for l in open(p):
        r=json.loads(l); d[r['file'].split('/')[-2]]=r
    return d
base, fixed = load('base'), load('fixed')
def oracle(n, v='8.6'):
    p=os.path.join(RAW,f'oracle-{v}',n+'.txt'); o={'err':None,'classes':{},'lm':{},'am':{},'cm':{}}
    if not os.path.exists(p): return None
    for l in open(p, errors='replace'):
        l=l.rstrip('\n')
        if l.startswith('ERR '): o['err']=l[4:]
        elif l.startswith('CLASS '): o['classes'][l[6:]]=1
        elif l.startswith('LM '): c,_,rest=l[3:].partition(' '); o['lm'][c]=rest.split()
        elif l.startswith('AM '): c,_,rest=l[3:].partition(' '); o['am'][c]=rest.split()
        elif l.startswith('CM '): c,_,rest=l[3:].partition(' '); o['cm'][c]=rest.split()
    return o
def tail(c): return c.split('::')[-1]
def struct(rec):
    """classes (kind5) and (class,method) pairs (kind6 under a class)"""
    cls=[];meth=[];cur=None
    for dep,name,kind,det,ln,col in rec.get('symbols',[]):
        if kind==5: cls.append(name); cur=name
        elif kind==6 and dep>=1 and cur is not None: meth.append((cur,name))
        if dep==0 and kind!=5: cur=None
    return cls,meth
LG=json.load(open(os.path.join(RAW,'legend-fixed.json')))
L.SEMANTIC_TOKEN_TYPES=LG['tokenTypes']; L.SEMANTIC_TOKEN_MODIFIERS=LG['tokenModifiers']
def semtok(rec, src):
    toks=L.decode_semantic_tokens(rec.get('semtok',[]),src)
    return [(t['line'],t['col'],t['length'],t['type'],tuple(t['modifiers'])) for t in toks]
res={}
for n in sorted(set(base)&set(fixed)):
    b,f=base[n],fixed[n]
    src=open(os.path.join(HERE,'..','fixtures','p2',n,'f.tcl'),newline='').read()
    o=oracle(n); o9=oracle(n,'9.0')
    ocls=sorted({tail(c) for c in (o or {}).get('classes',{})})
    olm={(tail(c),m) for c,ms in (o or {}).get('lm',{}).items() for m in ms}
    r={'oracle_classes':ocls,'oracle_err':(o or {}).get('err'),'oracle_9_agrees':(o and o9 and o['classes']==o9['classes'] and o['lm']==o9['lm'])}
    for tag,rec in (('base',b),('fixed',f)):
        c,m=struct(rec)
        r[tag]={'classes':sorted(set(c)),'methods':sorted(set(m)),
          'cls_found':sorted(set(c)&set(ocls)),'cls_missing':sorted(set(ocls)-set(c)),'cls_extra':sorted(set(c)-set(ocls)),
          'meth_found':sorted(set(m)&olm),'meth_missing':sorted(olm-set(m)),'meth_extra':sorted(set(m)-olm),
          'diag':[tuple(d) for d in rec['diag']]}
    bd={tuple(d[:3])+(d[4],) for d in b['diag']}; fd={tuple(d[:3])+(d[4],) for d in f['diag']}
    r['diag_new']=sorted(fd-bd); r['diag_gone']=sorted(bd-fd)
    # nav diffs
    bn,fn=b.get('nav',{}),f.get('nav',{})
    nd=[]
    for k in sorted(set(bn)|set(fn), key=lambda s:tuple(map(int,s.split(':')))):
        x,y=bn.get(k),fn.get(k)
        sx=(x[1],len(x[2])) if x and len(x)>2 else None; sy=(y[1],len(y[2])) if y and len(y)>2 else None
        if sx!=sy: nd.append([k,(x or y)[0],sx,sy])
    r['nav_diff']=nd
    ts_b,ts_f=semtok(b,src),semtok(f,src)
    r['sem_diff']=[('-',)+t for t in sorted(set(ts_b)-set(ts_f))]+[('+',)+t for t in sorted(set(ts_f)-set(ts_b))]
    r['sym_same']=b['symbols']==f['symbols']
    r['wall']=(b['wall'],f['wall'])
    res[n]=r
json.dump(res,open(os.path.join(RAW,'p2-results.json'),'w'),indent=1,default=list)
print(len(res),'fixtures compared')
