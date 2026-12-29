for n,q in(('lost-true','raises'),('gone-false','runs')):open(n+'.txt','w').write('\n'.join(k for k,t,R in X if t==q and R[B[1]] and not R[B[0]])+'\n')
