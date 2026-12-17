import json, sys
from pathlib import Path
from core import *
man=json.load(open('fx/manifest.json'))
def site_truth(site, sid, t):
    sid=int(sid)
    ex=t['marks'].count(sid)
    fails=[n for (m,n) in t['unk'] if m==sid]
    if ex==0: return 'NOTRUN'
    want=norm(site['name'])
    hit=[n for n in fails if norm(n)==want]
    if hit and len(hit)>=1 and ex==len(hit): return 'FAIL'
    if any(e.startswith(f'[{sid}] ') and 'invalid command name' not in e for e in t['errs']): return 'OTHER'
    if not fails: return 'OK'
    return 'OTHER'
if __name__=='__main__':
    prof=sys.argv[1]
    bad=0
    for f in man:
        files=[FX/fn for fn in f['order']] if False else [Path('fx')/f['name']/fn for fn in f['order']]
        t=tclsh_truth(TCLSH[prof],[p.resolve() for p in files])
        row=[]
        for sid,s in f['sites'].items():
            row.append(f"{sid}:{site_truth(s,sid,t)}")
        errs=[e for e in t['errs'] if 'invalid command name' not in e]
        print(f['name'].ljust(44),' '.join(row), ('  OTHERERR '+'|'.join(errs)[:150]) if errs else '')
