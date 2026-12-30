import json,sys
rows=[json.loads(l) for l in open(sys.argv[1])]
d={(r['pin'],r['suite'],r['backend']):r for r in rows}
f=lambda r: r['outcome'] if not r.get('counts') else '/'.join(str(r['counts'][k]) for k in('passed','skipped','failed'))+('' if r['outcome']=='ran' else ' '+r['outcome'])
print('pin','suite','C_pass_skip_fail','TclVM_pass_skip_fail','failed only in TclVM',sep='\t')
for p,s in sorted({k[:2] for k in d}):
    c,v=d[p,s,'C'],d[p,s,'TclVM']
    if c['outcome']=='missing': continue
    x=[t for t in v.get('failedTests',[]) if t not in c.get('failedTests',[])]
    print(p,s,f(c),f(v),' '.join(x) or (v['firstError'] if not v.get('counts') else ''),sep='\t')
