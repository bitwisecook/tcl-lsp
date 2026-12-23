import json,re,collections
iss=[json.loads(l) for l in open('issues.jsonl')]
iss=[x for x in iss if x["state"]=="open" or (x["closed_at"] or "")>="2026-12-02T19:22"]
W=collections.defaultdict(list)
for r in json.load(open('witness.json')): W[r['issue']].append(r)
V=collections.defaultdict(list)
for r in json.load(open('vm-work.json')): V[r['issue']].append(r)
out=[]
for x in iss:
    n,t=x['number'],x['title']; labs=[l if isinstance(l,str) else l['name'] for l in x['labels']]
    rs=W[n]; ev=[]; st='unproven'
    codes=re.findall(r'\b(?:[WESTIO]\d{3}|IRULE\d{4}|BIGIP\d{4})\b',t)
    dc=[c for c in codes if c[0]!='O']
    seen={d.split('@')[0] for r in rs for d in r['work']['diag']}
    rseen={d.split('@')[0] for r in rs for d in r['rust']['diag']}
    mis='iscompile' in t or any(c[0]=='O' for c in codes)
    if any(r['work']['bad'] for r in rs): st='fails'; ev.append('optimised output differs from tclsh 8.6')
    if n in V:
        b=[r for r in V[n] if any(a!=c for a,c in r['v'].values())]
        if b: st='fails'; ev.append('tclvm differs from tclsh')
        elif st!='fails': st='passes'; ev.append('tclvm matches tclsh 8.6 and 9.0')
    if rs and mis and st!='fails' and n not in V:
        rw=any('optimised:' in r['work'][k] for r in rs for k in('std','full'))
        rbad=any(r['rust']['bad'] for r in rs)
        if rw: st='passes'; ev.append('rewritten and output matches tclsh 8.6')
        elif rbad: st='passes'; ev.append('no rewrite made; `rust` breaks this example')
        else: st='check'; ev.append('no rewrite made on either check')
    if rs and dc and st in('unproven','check'):
        fp=re.search(r'false positive|reports|warns|false W|spurious|flags',t); fn=re.search(r'false negative|missing|misses|not reported|no longer|silent|ignores|lost',t)
        hit=set(dc)&seen
        if fn and hit: st='passes'; ev.append(','.join(hit)+' reported')
        elif fn: st='fails'; ev.append(','.join(dc)+' not reported')
        elif fp and not hit: st='passes'; ev.append(','.join(dc)+' not reported')
        elif fp: st='check'; ev.append(','.join(hit)+' still reported')
    if rs and st=='unproven' and x['state']=='closed' and all(r['work']['diag']==r['rust']['diag'] for r in rs): st='check'; ev.append('same diagnostics as `rust`')
    out.append(dict(n=n,title=t,state=x['state'],labels=labs,status=st,ev='; '.join(ev),ex=len(rs)))
json.dump(out,open('rows.json','w'))
print(collections.Counter((o['state'],o['status']) for o in out))
print('unproven no examples',sum(o['status']=='unproven' and not o['ex'] for o in out))
for s in('fails',): [print(o['n'],o['state'],o['title'][:110],'|',o['ev']) for o in out if o['status']==s]
