import sys,os,re
kind,idx,V=sys.argv[1],int(sys.argv[2]),sys.argv[3:]
sys.argv=['p','/x','8.6'];os.environ['KIND']=kind;os.environ['N']='8';p='/mnt/project-files/release-2.2.8/wunrel/p.py';s=open(p).read();s=s[:s.rindex('main()')];g={'__file__':p,'__name__':'w'};exec(compile(s,p,'exec'),g)
if kind=='link':fs,mains=g['links']()['proc.pkg+'];words=['work']
else:
    import random
    L=g['L'];ks=sorted(L.P);i=idx;pick=[ks[i*4+j] for j in range(4)];fs={};mains=[];words=L.P[pick[0]][1]
    for d,k in zip('abcd',pick):fs|={f'{d}/{f}':t for f,t in L.P[k][0].items()};mains.append(d+'/main.tcl')
b=g['runall'](fs,mains);own=sorted(f for f in fs if f[0]=='a') if kind!='link' else ['pk/lib.tcl']
for t in('v227','f11b'):
    g['S']='/home/user/bin/tcl-lsp-server-'+t;r=g['rename'](fs,own,[w for w in words if w in V])
    for k,x in r.items():
        if x[0]!='edits':print(t,*k,x[0],str(x[1:])[:260]);continue
        a=g['runall'](g['apply'](fs,x[1]),mains);print(t,*k,'edits',{m:sorted({e[1]+1 for e in x[1] if e[0]==m}) for m in sorted({e[0] for e in x[1]})},'BROKEN:',[(m,(q[2] or 'output')[:60]) for m,o,q in zip(mains,b,a) if re.sub('zfresh',k[0],str(q))!=re.sub('zfresh',k[0],str(o))])
if os.environ.get('SHOW'):
    for f,t in fs.items():print('---',f);print(t)
