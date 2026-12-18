#!/usr/bin/env python3
"""Score fixtures and list base->fixed changes. Writes results/scores.json and results/changes.tsv"""
import json, os, re, sys
from collections import defaultdict
HERE = os.path.dirname(os.path.abspath(__file__)); RES = os.path.join(HERE, '..', 'results'); FIX = os.path.join(HERE, '..', 'fixtures')
M = json.load(open(os.path.join(FIX, 'manifest.json')))
batch = json.load(open(os.path.join(RES, 'diag-batch.json')))
optcg = json.load(open(os.path.join(RES, 'opt-cg.json'))) if os.path.exists(os.path.join(RES, 'opt-cg.json')) else {}


def parse_diag(b):
    r = batch[b]
    data = json.loads(r['out'][:r['out'].rindex(']') + 1]) if r['out'].strip() else []
    d = {}
    for e in data:
        d[os.path.basename(e['file'])[:-5]] = [(x['code'], x['line'], x['column'], x['severity'], x['message']) for x in e['diagnostics']]
    return d


D = {b: parse_diag(b) for b in ('fixed', 'base')}
FAM = re.compile(r'^(W210|W211|W220|IRULE4005)$')


def sig(diags, var):
    return sorted((c, m) for (c, l, col, s, m) in diags if FAM.match(c) and (var in m))


def sigall(diags):
    return sorted((c, m) for (c, l, col, s, m) in diags if FAM.match(c))


def o124(opt):
    # names from "O124  Proc 'x'" summary lines or "# [O124] Unused proc — 'x'"
    return sorted(set(re.findall(r"O124\]? +(?:Proc|Unused proc[^']*) '([^']+)'", opt)))


def reach(cg):
    edges = defaultdict(set)
    for e in cg['edges']:
        edges[e['caller']].add(e['callee'])
    roots = [n['name'] for n in cg['nodes'] if n['name'].startswith('::when::')]
    seen = set(); st = list(roots)
    while st:
        x = st.pop()
        for y in edges.get(x, ()):
            if y not in seen:
                seen.add(y); st.append(y)
    return {s[2:] if s.startswith('::') else s for s in seen}


scores = {}
for fid, m in sorted(M.items()):
    row = {'family': m['family'], 'shape': m.get('shape'), 'form': m.get('form')}
    for b in ('fixed', 'base'):
        r = {}
        dg = D[b].get(fid)
        r['diag_codes'] = sorted((c, l) for (c, l, *_x) in dg) if dg is not None else None
        if m['family'] == 'c141':
            var = m['var']
            r['sig'] = sig(dg or [], var)
            tw = m.get('twin')
            r['twin_sig'] = sig(D[b].get(tw) or [], var) if tw and tw != fid else None
            ex = m['expect']
            if m.get('form') in ('cond', 'single', None) or tw is None:
                ok = True; why = []
                if tw and tw != fid and r['sig'] != r['twin_sig']:
                    ok = False; why.append('cond!=twin')
                r['shared_warn'] = False
                if ex in ('import', 'quiet') and r['sig']:
                    if r['twin_sig'] is not None and r['sig'] == r['twin_sig']:
                        r['shared_warn'] = True; why.append('cond==twin but both warn (pre-existing limitation, not a cond-specific gap)')
                    elif tw is None or tw == fid:
                        ok = False; why.append('unexpected diag %s' % [c for c, _ in r['sig']])
                if ex == 'warn' and not any(c == 'W210' for c, _ in r['sig']):
                    ok = False; why.append('no W210')
                if ex == 'none' and r['sig']:
                    ok = False; why.append('diag on unrelated var')
                r['ok'] = ok; r['why'] = why
                oc = optcg.get(fid, {}).get(b, {}).get('opt')
                if oc:
                    out = oc['out']
                    r['opt_O126_O109'] = bool(re.search(r'O126|O109', out))
                    r['opt_keeps_writes'] = bool(re.search(r'set mode 1', out)) if var == 'mode' else None
                    r['opt_cpu'] = oc.get('cpu'); r['opt_rc'] = oc['rc']
        else:
            oc = optcg.get(fid, {}).get(b, {})
            opt = oc.get('opt', {}).get('out', '')
            cgr = oc.get('cg', {})
            try:
                cg = json.loads(cgr['out'])
                rc = reach(cg)
            except Exception:
                cg = None; rc = None
            r['o124'] = o124(opt)
            r['reach'] = sorted(rc) if rc is not None else None
            r['edges'] = sorted((e['caller'], e['callee']) for e in cg['edges']) if cg else None
            live = set(x.lstrip(':') for x in m['live']); dead = set(x.lstrip(':') for x in m['dead'])
            ok = True; why = []
            if rc is not None and not live <= rc:
                ok = False; why.append('missing edge/live not reachable: %s' % sorted(live - rc))
            if rc is not None and (dead & rc):
                ok = False; why.append('dead proc reachable: %s' % sorted(dead & rc))
            got = set(x.lstrip(':') for x in r['o124'])
            if got != dead:
                ok = False; why.append('O124 got %s want %s' % (sorted(got), sorted(dead)))
            r['ok'] = ok; r['why'] = why
            r['cpu'] = {k: v.get('cpu') for k, v in oc.items()}
        row[b] = r
    scores[fid] = row
json.dump(scores, open(os.path.join(RES, 'scores.json'), 'w'), indent=1)

# totals
tot = defaultdict(lambda: defaultdict(int))
for fid, row in scores.items():
    for b in ('fixed', 'base'):
        if 'ok' in row[b]:
            tot[(row['family'], b)]['ok' if row[b]['ok'] else 'bad'] += 1
for k, v in sorted(tot.items()):
    print(k, dict(v))

# changes between base and fixed (all fixtures incl twins): full diag list and opt/cg
lines = ['fixture\tfamily\twhat\tbase\tfixed\tverdict']
for fid, m in sorted(M.items()):
    db = D['base'].get(fid) or []; df = D['fixed'].get(fid) or []
    kb = sorted((c, l) for (c, l, *_x) in db); kf = sorted((c, l) for (c, l, *_x) in df)
    mb = sorted(x for x in db); mf = sorted(x for x in df)
    if mb != mf:
        lines.append('\t'.join([fid, m['family'], 'diag', ' '.join('%s@%d' % x for x in kb), ' '.join('%s@%d' % x for x in kf), '']))
    sb, sf = scores[fid]['base'], scores[fid]['fixed']
    if m['family'] == 'c149':
        for key in ('o124', 'edges'):
            if sb.get(key) != sf.get(key):
                lines.append('\t'.join([fid, m['family'], key, json.dumps(sb.get(key)), json.dumps(sf.get(key)), '']))
    else:
        if sb.get('opt_O126_O109') != sf.get('opt_O126_O109') and 'opt_O126_O109' in sb:
            lines.append('\t'.join([fid, m['family'], 'opt O126/O109', str(sb.get('opt_O126_O109')), str(sf.get('opt_O126_O109')), '']))
open(os.path.join(RES, 'changes.tsv'), 'w').write('\n'.join(lines) + '\n')
print(len(lines) - 1, 'change rows')
