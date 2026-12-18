#!/usr/bin/env python3
"""Score CLI (and LSP) results against the tclsh oracle.  Writes results/scores.json and results/tables.md"""
import json, pathlib, collections, sys
ROOT = pathlib.Path(__file__).resolve().parent.parent
man = {m['name']: m for m in json.load(open(ROOT / 'fixtures/manifest.json'))}
oracle = json.load(open(ROOT / 'results/oracle.json'))
key = lambda s: tuple(int(x) for x in s.split('.'))
DIALECTS = ['tcl8.4', 'tcl8.5', 'tcl8.6', 'tcl9.0', 'tcl9.1']

def load(p):
    p = ROOT / 'results' / p
    return json.load(open(p)) if p.exists() else {}

def load_cli(b):
    r = dict(load(f'cli-{b}.json'))
    for extra in (f'cli-{b}-l.json', f'cli-{b}-m.json', f'perf-{b}.json'):
        for n, per in load(extra).items():
            for d, v in per.items():
                r.setdefault(n, {}).setdefault(d, v)    # batch result wins; perf singles only add the i-* fixtures
    return r

# Hand overrides (evidence in REPORT.md): the oracle payload is a single value, but eval "puts $x" embeds the tainted text in the
# evaluated script, so a payload such as `hello; puts MARK` runs code on 8.4-9.1.
TRUTH_OVERRIDE = {'k-sink-quoted-eval': True, 'm-quoted-eval': True}

def truth(name, d):
    m = man[name]
    if name in TRUTH_OVERRIDE: return TRUTH_OVERRIDE[name]
    if m['static_only']: return None
    v = d[3:]
    o = oracle[name].get(v)
    if not o or not o['valid'] or key(v) < key(m['minver']): return None
    return o['truth']

def warn_of(name, diags, base1):
    """diags: [line,col,code,msg]; base1: True if lines are 1-based.  Returns (warn_at_sink, stray_T)"""
    m = man[name]
    code = m['code'] or 'T100'
    sl = m['sink_line']
    at = [x for x in diags if x[2] == code and (x[0] if base1 else x[0] + 1) == sl]
    stray = [x for x in diags if x[2] in ('T100', 'T105') and (x[0] if base1 else x[0] + 1) != sl]
    return bool(at), stray

def outcome(t, w):
    if t is None: return 'NA'
    return ('TP' if w else 'FN') if t else ('FP' if w else 'TN')

def score(results, base1=True):
    out = {}
    for name, per in results.items():
        if name not in man or man[name]['static_only']: continue
        for d, r in per.items():
            if isinstance(r, dict) and r.get('err'): out.setdefault(name, {})[d] = dict(o='ERR', err=r['err'][:100]); continue
            diags = r['diags']
            w, stray = warn_of(name, diags, base1)
            out.setdefault(name, {})[d] = dict(o=outcome(truth(name, d), w), warn=w, stray=len(stray), secs=r.get('secs'))
    return out

if __name__ == '__main__':
    res = {}
    for b in ['fixed', 'base']:
        res[b] = {'cli': score(load_cli(b), True)}
        for lang in ['tcl8.6', 'tcl9.0']:
            L = load(f'lsp-{b}-{lang}.json')
            res[b][f'lsp-{lang}'] = {n: {lang: dict(o=outcome(truth(n, lang), warn_of(n, r['diags'], False)[0]), warn=warn_of(n, r['diags'], False)[0], stray=len(warn_of(n, r['diags'], False)[1]), secs=r.get('secs'))}
                                     for n, r in L.items() if r.get('ok')}
    json.dump(res, open(ROOT / 'results/scores.json', 'w'), indent=0)
    print('scored')
