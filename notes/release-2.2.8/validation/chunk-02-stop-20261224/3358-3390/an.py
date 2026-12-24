import pickle,sys,collections
cs,res=pickle.load(open(sys.argv[1],'rb'))
bad=collections.defaultdict(list); n=0
for v,i,codes,out,dg in res:
    if v!='A': continue
    n+=1; k,t=cs[i]; live=k[3]
    d=[c for c in codes if c in('O109','O126','O124')]
    w=[x for x in dg if x[:4] in('W211','W220')]
    w10=[x for x in dg if x[:4]=='W210']
    if not live and k[1]=='cmd' and k[0]=='set': print('early',k[2],w10)
    if live and (d or w): bad[(k[1] or k[0]) ].append((k,d,w))
    if not live and not (d or w): bad['KEPT '+k[2]].append((k,))
print(n,'cases')
for r,l in sorted(bad.items(),key=lambda x:-len(x[1])): print(len(l),r,l[:2])
