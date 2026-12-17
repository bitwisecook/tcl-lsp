import json, collections
rows=json.load(open('results/diag-rows.json'))
nav=json.load(open('results/nav-rows.json'))
out=[]
def P(s=""): out.append(s); print(s)
fam=lambda f: f[0] if f[0]!='c' else 'c'
FN={'a':'A import basics','b':'B export/re-export','c':'C source mutation/chains','d':'D forget','e':'E namespace delete','f':'F namespace path','g':'G origin/info commands','h':'H ensembles','i':'I qualified rename (nav)','j':'J composition/control flow'}
CL=("TP","TN","FP","FN","IND")
def tab(sel):
    c=collections.Counter(r['cls'] for r in sel); return " | ".join(str(c.get(k,0)) for k in CL)
P("### Diagnostics per site (W138 under tcl8.4+tcl8.5, CLI) by family: TP|TN|FP|FN|IND")
P("family | fixed | baseline"); P("---|---|---")
for k,v in FN.items():
    sel=lambda b:[r for r in rows if r['src']=='cli' and r['code']=='W138' and r['profile'] in('tcl8.4','tcl8.5') and r['fixture'][0]==k and r['bin']==b]
    P(f"{v} | {tab(sel('fixed'))} | {tab(sel('base'))}")
sel=lambda b:[r for r in rows if r['src']=='cli' and r['code']=='W138' and r['profile'] in('tcl8.4','tcl8.5') and r['bin']==b]
P(f"**all** | {tab(sel('fixed'))} | {tab(sel('base'))}")
P(); P("### W138 on tcl8.6/9.0/9.1 (must be absent): CLI sites flagged")
for b in('fixed','base'):
    P(f"{b}: " + str(sum(r['found'] for r in rows if r['src']=='cli' and r['code']=='W138' and r['profile'] in('tcl8.6','tcl9.0','tcl9.1') and r['bin']==b)))
P(); P("### W123 (CLI, unqualified call sites, all profiles) TP|TN|FP|FN|IND")
for b in('fixed','base'):
    P(f"{b}: {tab([r for r in rows if r['src']=='cli' and r['code']=='W123' and r['bin']==b])}")
P(); P("### Settled LSP (tcl8.5), W138 / W123")
for code in('W138','W123'):
    for b in('fixed','base'):
        P(f"{code} {b}: {tab([r for r in rows if r['src']=='lsp' and r['code']==code and r['bin']==b])}")
idx=collections.defaultdict(dict)
for r in rows:
    idx[(r['src'],r['fixture'],r['profile'],r['site'],r['code'])][r['bin']]=r
good=lambda c:c in('TP','TN')
reg=[k for k,v in idx.items() if 'base' in v and good(v['base']['cls']) and v['fixed']['cls'] in('FP','FN')]
imp=[k for k,v in idx.items() if 'base' in v and not good(v['base']['cls']) and v['base']['cls']!='IND' and good(v['fixed']['cls'])]
P(); P(f"### Fixed vs baseline per (site,profile,source): improved={len(imp)} regressed={len(reg)}")
rf=collections.Counter((k[0],k[1]) for k in reg)
for k,n in sorted(rf.items()): P(f"regressed {k[0]} {k[1]}: {n} (profiles/sites)")
cf=collections.Counter(k[1] for k in imp if k[0]=='cli' and k[2]=='tcl8.5'); P(f"improved fixtures (cli, tcl8.5): {len(cf)}")
P(); P("### Navigation (tcl8.5, LSP hover+definition at each site that has a tclsh ground truth) ")
for b in('fixed','base'):
    s=[r for r in nav if r['bin']==b]
    P(f"{b}: sites={len(s)} def_ok={sum(r['def_ok'] for r in s)} hover_ok={sum(r['hover_ok'] for r in s)} both_ok={sum(r['def_ok'] and r['hover_ok'] for r in s)}")
ni=collections.defaultdict(dict)
for r in nav: ni[(r['fixture'],r['site'])][r['bin']]=r
P(f"nav improved(def or hover): {sum(1 for v in ni.values() if (v['fixed']['def_ok'] and not v['base']['def_ok']) or (v['fixed']['hover_ok'] and not v['base']['hover_ok']))}; regressed: {sum(1 for v in ni.values() if (v['base']['def_ok'] and not v['fixed']['def_ok']) or (v['base']['hover_ok'] and not v['fixed']['hover_ok']))}")
for kind in('proc','builtin','none'):
    P(f"expected={kind}: " + ", ".join(f"{b} both_ok={sum(1 for r in nav if r['bin']==b and r['expect']['kind']==kind and r['def_ok'] and r['hover_ok'])}/{sum(1 for r in nav if r['bin']==b and r['expect']['kind']==kind)}" for b in('fixed','base')))
open('results/tables.md','w').write("\n".join(out))
