import json,sys
r=json.load(open(sys.argv[1]))
for k,v in r.items():
    for b in ('base','fixed'):
        d=v[b]['diag']
        try: ds=[(x['code'],x['line']) for e in json.loads(d['out']) for x in e['diagnostics']]
        except Exception as e: ds=('ERR',d['out'][:100])
        try:
            cg=json.loads(v[b]['cg']['out']); edges=[(e['caller'],e['callee']) for e in cg['edges']]
        except Exception: edges='ERR'
        opt=v[b]['opt']['out']
        print(k,b,ds,edges,[l[:40] for l in opt.splitlines() if l.startswith('# [O')],[v[b][s]['t'] for s in ('diag','cg','opt')])
