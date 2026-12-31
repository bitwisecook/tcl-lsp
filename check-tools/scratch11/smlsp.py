import sys,pathlib
sys.path.insert(0,'/home/user/tcl-lsp/.claude/skills/tcl-probe');import tcl_probe as T
R=pathlib.Path('/tmp/r/smtwo')
for k in sorted(p.name for p in R.iterdir()):
    o=[]
    for t in('p10z','f11a','v227'):
        with T.LspSession(R/k,pathlib.Path('/home/user/bin/tcl-lsp-server-'+t),60) as s:
            u=s.open(R/k/'main.tcl','tcl9.0');d=s.diagnostics_for(u,20) if t else 0
            d=d if isinstance(d,list) else d.get('items') or d.get('diagnostics')
            o.append(f"{t} {sum('W308' in str(x.get('code')) for x in d)}")
    print(f'{k:12}',*o,flush=True)
