#!/usr/bin/env python3
"""Totals restricted to the intended fixture lists; writes results/final-stats.json and prints."""
import json
from collections import Counter, defaultdict
from pathlib import Path
root = Path(__file__).resolve().parent.parent
def lst(*fs): return {x for f in fs for x in (root/f).read_text().split()}
out = {}
for prof, names, dials in [('full', lst('core.txt','core2.txt','core3.txt','core4.txt'), ['8.4','8.5','8.6','9.0','9.1']),
                           ('aggressive', lst('agg.txt'), ['8.6','9.1'])]:
    cmp_ = json.loads((root/'results'/f'cmp-{prof}.json').read_text())
    res = {'fixtures': len(names), 'dialects': dials}
    for label in ('fixed','base'):
        c = Counter(); mm = []
        for v in dials:
            for n in names:
                e = cmp_[label][v].get(n)
                if e is None or e['status']=='NOOPT': c['MISSING']+=1; continue
                c[e['status']]+=1
                if e['status']=='MISMATCH': mm.append((v,n))
        res[label] = {'cells': dict(c), 'mismatch': sorted(mm)}
    fm=set(map(tuple,res['fixed']['mismatch'])); bm=set(map(tuple,res['base']['mismatch']))
    res['fixed_only_mismatch_cells']=len(fm-bm); res['fixed_only_mismatch_fixtures']=sorted({n for _,n in fm-bm})
    res['base_only_mismatch_cells']=len(bm-fm); res['both_mismatch_fixtures']=sorted({n for _,n in fm&bm})
    # fold differences
    diff = []; fixed_more=0; base_more=0; changed_text=0
    for v in dials:
        for n in names:
            ft=(root/'results'/'opt'/'fixed'/prof/f'tcl{v}'/f'{n}.tcl'); bt=(root/'results'/'opt'/'base'/prof/f'tcl{v}'/f'{n}.tcl')
            if not ft.exists() or not bt.exists(): continue
            if ft.read_text()!=bt.read_text():
                changed_text+=1
                fc=(ft.with_suffix('.codes')).read_text().split(); bc=(bt.with_suffix('.codes')).read_text().split()
                diff.append({'v':v,'name':n,'fixed_codes':fc,'base_codes':bc,'fixed_status':cmp_['fixed'][v][n]['status'],'base_status':cmp_['base'][v][n]['status']})
    res['rewrite_differs_cells']=changed_text
    res['rewrite_differs_fixtures']=len({d['name'] for d in diff})
    res['rewrite_differs_and_fixed_mismatch_only']=sorted({(d['v'],d['name']) for d in diff if d['fixed_status']=='MISMATCH' and d['base_status']=='MATCH'})
    res['rewrite_differs_benign']=sum(1 for d in diff if d['fixed_status']=='MATCH' and d['base_status']=='MATCH')
    # codes seen
    oc = Counter(c for v in dials for n in names for l in ('fixed',) for c in set((root/'results'/'opt'/l/prof/f'tcl{v}'/f'{n}.codes').read_text().split()) if (root/'results'/'opt'/l/prof/f'tcl{v}'/f'{n}.codes').exists())
    res['fixed_codes_fixture_cells']=dict(oc)
    bc2 = Counter(c for v in dials for n in names for c in set((root/'results'/'opt'/'base'/prof/f'tcl{v}'/f'{n}.codes').read_text().split()) if (root/'results'/'opt'/'base'/prof/f'tcl{v}'/f'{n}.codes').exists())
    res['base_codes_fixture_cells']=dict(bc2)
    res['diffs']=diff
    out[prof]=res
(root/'results'/'final-stats.json').write_text(json.dumps(out, indent=1))
for p,r in out.items():
    print(p, r['fixtures'], 'fixtures x', r['dialects'])
    for k in ('fixed','base'): print(' ',k, r[k]['cells'], 'mismatch cells', len(r[k]['mismatch']))
    print('  fixed-only mismatch cells', r['fixed_only_mismatch_cells'], r['fixed_only_mismatch_fixtures'])
    print('  both', r['both_mismatch_fixtures'])
    print('  rewrite differs cells', r['rewrite_differs_cells'], 'fixtures', r['rewrite_differs_fixtures'], 'benign', r['rewrite_differs_benign'])
    print('  codes fixed', r['fixed_codes_fixture_cells']); print('  codes base', r['base_codes_fixture_cells'])
