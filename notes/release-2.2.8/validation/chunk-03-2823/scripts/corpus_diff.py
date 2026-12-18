import json, collections, pathlib
R = pathlib.Path(__file__).resolve().parent.parent / 'results'
F = json.load(open(R / 'corpus-all-fixed.json')); B = json.load(open(R / 'corpus-all-base.json'))
files = sorted(set(F) & set(B))
err = [f for f in files if F[f]['err'] or B[f]['err']]
new, lost, other = [], [], collections.Counter()
tcount = collections.Counter()
for f in files:
    if f in err: continue
    fb = collections.Counter((x[0], x[1], x[2]) for x in B[f]['diags']); ff = collections.Counter((x[0], x[1], x[2]) for x in F[f]['diags'])
    for k in (ff - fb):
        (new if k[2].startswith('T') else None) is not None and new.append((f, k, next(x[3] for x in F[f]['diags'] if tuple(x[:3]) == k)))
        if not k[2].startswith('T'): other[('gained', k[2])] += 1
    for k in (fb - ff):
        if k[2].startswith('T'): lost.append((f, k, next(x[3] for x in B[f]['diags'] if tuple(x[:3]) == k)))
        else: other[('lost', k[2])] += 1
    for x in F[f]['diags']:
        if x[2].startswith('T'): tcount[('fixed', x[2])] += 1
    for x in B[f]['diags']:
        if x[2].startswith('T'): tcount[('base', x[2])] += 1
out = [f'files compared: {len(files)} (errors/timeouts: {len(err)})', f'T-diagnostics fixed: {sum(v for k, v in tcount.items() if k[0]=="fixed")}, base: {sum(v for k, v in tcount.items() if k[0]=="base")}', f'by code: {dict(tcount)}', f'NEW T warnings (fixed only): {len(new)}', f'LOST T warnings (base only): {len(lost)}', f'non-T differences: {dict(other)}', '']
for f, k, m in new: out.append(f'NEW  {f}:{k[0]}:{k[1]} {k[2]} {m}')
for f, k, m in lost: out.append(f'LOST {f}:{k[0]}:{k[1]} {k[2]} {m}')
for f in err: out.append(f'ERR {f} fixed={F[f]["err"]} base={B[f]["err"]}')
(R / 'corpus-diff.txt').write_text('\n'.join(out) + '\n')
print('\n'.join(out[:60]))
