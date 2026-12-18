import json, score as S
man = S.man
F = S.score(S.load_cli('fixed'), True); B = S.score(S.load_cli('base'), True)
def cell(sc, n):
    return ' '.join(f"{d[3:]}:{sc[n][d]['o']}" for d in S.DIALECTS if d in sc.get(n, {}))
with open(S.ROOT / 'results/matrix.tsv', 'w') as f:
    f.write('fixture\tcategory\tsink\tsink_line(1-based)\tsource\tknown\tnote\ttruth(per release)\tbase\tfixed\n')
    for n, m in man.items():
        if m['static_only']: continue
        tr = ' '.join(f"{d[3:]}:{'MARK' if S.truth(n, d) else ('clean' if S.truth(n, d) is False else 'n/a')}" for d in S.DIALECTS)
        f.write('\t'.join([n, m['cat'], m['sink'], str(m['sink_line']), m['src'], m['known'] or '', m['note'], tr, cell(B, n), cell(F, n)]) + '\n')
print('matrix rows', sum(1 for m in man.values() if not m['static_only']))
