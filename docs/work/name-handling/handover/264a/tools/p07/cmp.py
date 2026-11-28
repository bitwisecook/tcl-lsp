#!/usr/bin/env python3
"""cmp.py RUNFILE: compare a draft/it run with the baseline (tests0.tsv col4)."""
import json,re,sys,os
H=os.path.dirname(os.path.abspath(__file__))
rep=json.load(open(H+'/report.json'))
o2m={v['out'][:-3].replace('/','::'):m for m,v in rep.items()}
base={}
for l in open(H+'/tests0.tsv'):
    p=l.rstrip('\n').split('\t'); base[p[0]]=p[3]=='1'
res={}
for l in open(sys.argv[1]):
    m=re.match(r'^test (unit_p07::\S+) \.\.\. (ok|FAILED|ignored)',l)
    if not m: continue
    name=m.group(1)[len('unit_p07::'):]
    mod,_,tn=name.rpartition('::')
    om=o2m.get(mod)
    if om is None: print('UNMAPPED',name); continue
    res[om+'::'+tn]=m.group(2)
newfail=[k for k,v in res.items() if v=='FAILED' and not base.get(k,False)]
fixed=[k for k,v in res.items() if v=='ok' and base.get(k,False)]
unknown=[k for k in res if k not in base]
print('ran',len(res),'fail',sum(v=='FAILED' for v in res.values()),'newfail',len(newfail),'now-pass',len(fixed),'notinbase',len(unknown))
for k in newfail: print('NEW',k)
for k in unknown: print('EXTRA',k)
json.dump(res,open(H+'/lastrun.json','w'))
