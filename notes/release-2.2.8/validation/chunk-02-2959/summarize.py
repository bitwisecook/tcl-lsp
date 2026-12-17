#!/usr/bin/env python3
"""Reads results.json and writes summary.md (tables used by REPORT.md)."""
import json, collections
r = json.load(open('results.json'))
rows = [x for x in r['part2'] if 'target_idx' in x]
stray = [x for x in r['part2'] if x.get('stray')]
out = []
P = out.append
CLIS = ['fixed', 'base', 'pre3072']

def cnt(s, v, filt):
    c = collections.Counter(x[s]['cls'] for x in rows if s in x and filt(x) and (v == 'ALL' or x['version'] == v))
    st = sum(1 for x in stray if x['surface'] == s and filt(x) and (v == 'ALL' or x['version'] == v))
    return c, st

def table(filt, title, vers=('8.4', '8.5', '8.6', '9.0', '9.1', 'ALL')):
    P(f'### {title}\n')
    P('| surface | dialect | rows | TP | TN | FP | FP stray | FN | IND |')
    P('|---|---|---|---|---|---|---|---|---|')
    for s in CLIS + ['lsp']:
        for v in vers:
            if s == 'lsp' and v not in ('8.6', '9.1', 'ALL'):
                continue
            if s == 'lsp' and v == 'ALL':
                vv = 'ALL (8.6+9.1)'
            else:
                vv = v
            c, st = cnt(s, v, filt)
            n = sum(c.values())
            P(f"| {s} | {vv} | {n} | {c['TP']} | {c['TN']} | {c['FP']} | {st} | {c['FN']} | {c['IND']} |")
    P('')

table(lambda x: True, 'All rows (per target x dialect)')
table(lambda x: x['scope'] == 'in', 'In-scope rows only (shapes #3066 claims)', ('8.6', '9.1', 'ALL'))
P('### Fixed binary by fixture group, tcl8.6 (in-scope rows)\n')
P('| group | meaning | rows | TP | TN | FP | stray FP | FN | IND |')
P('|---|---|---|---|---|---|---|---|---|')
names = dict(c='core phases/options/eager', s='structural wrappers', a='alias/rename/import', u='user proc test', m='misc', e='eager read of set var', b='setters inside scripts', x='later set / catch')
for g in 'csaumebx':
    f = lambda x, g=g: x['group'] == g and x['scope'] == 'in'
    c, st = cnt('fixed', '8.6', f)
    P(f"| {g} | {names[g]} | {sum(c.values())} | {c['TP']} | {c['TN']} | {c['FP']} | {st} | {c['FN']} | {c['IND']} |")
P('')
P('### Fixed binary by spelling, tcl8.6 (in-scope rows)\n')
P('| spelling | rows | TP | TN | FP | stray FP | FN | IND |')
P('|---|---|---|---|---|---|---|---|')
for sp in ['glob', 'one', 'rel', 'qual', 'qrel']:
    f = lambda x, sp=sp: x['spelling'] == sp and x['scope'] == 'in'
    c, st = cnt('fixed', '8.6', f)
    P(f"| {sp} | {sum(c.values())} | {c['TP']} | {c['TN']} | {c['FP']} | {st} | {c['FN']} | {c['IND']} |")
P('')
# transitions at 8.6/9.1
for v in ('8.6', '9.1'):
    rr = [x for x in rows if x['version'] == v]
    reg_fn = [x for x in rr if x['truth'] == 'E' and x['base']['warned'] and not x['fixed']['warned']]
    reg_fp = [x for x in rr if x['truth'] == 'ok' and not x['ind_flag'] and not x['base']['warned'] and x['fixed']['warned']]
    fixed_fn = [x for x in rr if x['truth'] == 'E' and not x['base']['warned'] and x['fixed']['warned']]
    fixed_fp = [x for x in rr if x['truth'] == 'ok' and not x['ind_flag'] and x['base']['warned'] and not x['fixed']['warned']]
    P(f'Transitions base -> fixed at tcl{v} (rows): silent->FP {len(reg_fp)}; reported->missed {len(reg_fn)}; FN->TP {len(fixed_fn)}; FP->TN {len(fixed_fp)}\n')
# anchors
P('### TP anchor accuracy (exact line:col of the read, columns in characters)\n')
P('| surface | TP rows | exact anchor | anchor on wrong column/line |')
P('|---|---|---|---|')
for s in CLIS + ['lsp']:
    tp = [x for x in rows if s in x and x[s]['cls'] == 'TP']
    ok = sum(x[s]['anchor_ok'] for x in tp)
    P(f'| {s} | {len(tp)} | {ok} | {len(tp)-ok} |')
P('')
bad = [x for x in rows if x['fixed']['cls'] == 'TP' and not x['fixed']['anchor_ok'] and x['version'] == '8.6']
P('Fixed TP rows with a wrong anchor (tcl8.6): ' + (', '.join(f"{x['fixture']} {x['fixed']['pos']} vs {x['line1']}:{x['col1']}" for x in bad) or 'none') + '\n')
# CLI vs LSP
dis = []
for x in rows:
    if 'lsp' in x:
        a = sorted(map(tuple, x['fixed']['pos'])); b = sorted(map(tuple, x['lsp']['pos']))
        if x['fixed']['warned'] != x['lsp']['warned'] or [(l - 1, c - 1) for l, c in a] != b:
            dis.append((x['fixture'], x['version'], x['fixed']['pos'], x['lsp']['pos']))
P(f'CLI(fixed) vs settled LSP disagreements on target rows (tcl8.6, tcl9.1): {len(dis)} {dis[:10]}\n')
sd = [(x['fixture'], x['version'], x['surface'], x['pos']) for x in stray if x['surface'] in ('fixed', 'lsp') and x['version'] in ('8.6', '9.1')]
fx = collections.Counter((a, b, pos[0], pos[1]) for a, b, s, pos in sd if s == 'fixed')
lx = collections.Counter((a, b, (pos[0] + 1), (pos[1] + 1)) for a, b, s, pos in sd if s == 'lsp')
P(f'CLI vs LSP stray W210 disagreements: {sum(1 for k in set(fx) | set(lx) if fx[k] != lx[k])}\n')
P('Suppressed W210 rows (fixed CLI, --show-suppressed): ' + str(sum(x['suppressed_w210'] for x in r['part2'] if 'suppressed_w210' in x and x['surface'] == 'fixed')) + '\n')
P('Generator-intent vs tclsh mismatches (intent only; scoring uses tclsh): ' + str(sorted({(m['fixture'].rsplit('_', 1)[0], m['version']) for m in r['generator_vs_tclsh_mismatch']})) + '\n')
p1 = r['part1']
P('### Part 1\n')
P(f"rows {len(p1)}; fixture sha matches {sum(x['fixture_sha_matches'] for x in p1)}; CLI == receipt {sum(x['cli_matches_receipt'] for x in p1)}; LSP == receipt {sum(x.get('lsp_matches_receipt', 0) for x in p1)}; CLI == LSP {sum(x.get('cli_eq_lsp', 0) for x in p1)}; suppressed W210 {sum(x['suppressed_w210_fixed'] for x in p1)}; settled {sum(x.get('lsp_publish') == 'settled' for x in p1)}\n")
open('summary.md', 'w').write('\n'.join(out))
print('\n'.join(out))
