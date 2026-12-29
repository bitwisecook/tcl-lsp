exec(open('p.py').read().split("B=sys.argv[1:]")[0])
for k in('plain.first','plain.last','cmt1.last','cb_q.first','cmt1.first','ob_q.first','multi.first'):
    for b in('rs29','06j'):
        s=[l for l in run(b,['stats','-'],C[k]).split('\n') if 'loc' in l];q=run(b,['query','.ltm.rule[]','-'],C[k])
        print(k,b,s,repr(q)[:300])
        print('   ',b,repr(run(b,['redact','-'],C[k]))[:160] if b=='06j' else '')
