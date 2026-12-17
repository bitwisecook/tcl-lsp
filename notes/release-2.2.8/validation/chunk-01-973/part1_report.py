import json
rec=json.load(open('/home/user/audit/notes/973/repros/eb43eccf-replay.json'))
new=[]
for p in ['tcl8.4','tcl8.5','tcl8.6','tcl9.0','tcl9.1']:
    new+=json.load(open(f'results/part1-fixed-{p}.json'))
json.dump(new,open('results/part1-fixed-all.json','w'),indent=1)
def nrm(nv):
    out=[]
    for n in nv:
        d=n['definition']; locs=[(l['line0'],l['col0'],l['text']) for l in d['locations']]
        out.append((n['needle'],tuple(locs),n['hover']['status']))
    return out
ro={(r['case'],r['profile']):r for r in rec if 'profile' in r}
rn={(r['case'],r['profile']):r for r in new if 'profile' in r}
cases=[]
for r in rec:
    if 'profile' in r and r['case'] not in cases: cases.append(r['case'])
profs=['tcl8.4','tcl8.5','tcl8.6','tcl9.0','tcl9.1']
agree=sum(rn[k]['agree'] for k in rn)
print(f"CLI==LSP rows: {agree}/{len(rn)}")
print("| fixture | W123 (line0:col0, 0-based) CLI=LSP on all 5 profiles | other codes | nav: needle -> definition count (hover) | vs eb43eccf receipt |")
print("|---|---|---|---|---|")
tot_w=0
for c in cases:
    ws=set(); oth=set(); agr=True; navs={}
    dd=[]
    for p in profs:
        r=rn[(c,p)]
        agr&=r['agree']
        ws.add(tuple(tuple(x[1:]) for x in r['cli'] if x[0]=='W123'))
        oth.add(tuple(tuple(x) for x in r['cli'] if x[0]!='W123'))
        navs[p]=nrm(r['navigation'])
        o=ro[(c,p)]
        if o['cli']!=r['cli'] or o['lsp']!=r['lsp']: dd.append(f'DIAG {p}')
        for a,b in zip(nrm(o['navigation']),navs[p]):
            if a!=b: dd.append(f'{p}:{a[0]} {"def" if a[1]!=b[1] else "hover "+a[2]+"->"+b[2]}')
    uniform = len(ws)==1
    w=sorted(ws)[0] if uniform else ws
    tot_w+= len(sorted(ws)[0])*5 if uniform else 0
    nv=navs['tcl8.6']
    navtxt='; '.join(f"`{n}`->{len(d)} ({h})" for n,d,h in nv)
    nvu = all(navs[p]==nv for p in profs)
    print(f"| {c} | {', '.join(f'{a}:{b}' for a,b in w)}{'' if uniform else ' (VARIES)'} | {'none' if oth=={()} else sorted(oth)[0] if len(oth)==1 else 'VARIES'} | {navtxt}{'' if nvu else ' (VARIES by profile)'} | {'identical diagnostics; '+('nav identical' if not dd else '; '.join(sorted(set(dd)))[:200])} |")
print('total W123 over 60 rows:',tot_w)
