exec(open('p.py').read().split("B=sys.argv[1:]")[0])
for k in('cmt1.last','cb_q.first'):
    for b in('rs29','06j'):print(k,b,run(b,['stats','-'],C[k]))
