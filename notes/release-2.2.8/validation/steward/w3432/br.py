import p,sys
Q={}
BR={'if':'if {%s} {set k 7} else {set k 8}','sw':'switch %s {0 {set k 7} default {set k 8}}','one':'set k 6; if {%s} {set k 7}','eli':'if {%s} {set k 7} elseif {0} {set k 9} else {set k 8}'}
for b,t in BR.items():
  for h,(d,c) in p.HELP.items():
    Q[f'T.{h}.{b}']=d+'\nproc f {n} {'+t%'$n'+'; '+c+'; return x}\nputs [f 1][f 0]\n'
  for h,(d,c) in p.METH.items():
    for w in('my','[self]'): Q[f'M.{h}.{b}{w[0]}'.replace('[','s')]='oo::class create A {\n '+d+'\n method f {n} {'+t%'$n'+f'; puts [{w} {c}]; return x}}\n}}\nputs [catch {{[A new] f 1}} m]$m\n'
  for h,d in p.PR.items():
    for c,z in p.CL.items():
      Q[f'I.{h}.{c}.{b}']=d+'\nproc p2 {n} { log local0. $n }\nwhen HTTP_REQUEST {\n    '+(t%('[HTTP::uri] eq "/u1"' if b!='sw' else '[string length [HTTP::uri]]')).replace('set k','set d')+'\n    '+z+'\n}\n'
p.P.clear();p.P.update(Q)
from concurrent.futures import ThreadPoolExecutor
for b in sys.argv[1:]:
    with ThreadPoolExecutor(8) as e:R=list(e.map(p.f,[(k,s,b) for k,s in Q.items()]))
    bad=[r for r in R if r[1]=='BAD'];print(b,len(R),'skip',sum(r[1]=='skip' for r in R),'wrong',len(bad),' '.join(r[0] for r in bad)[:1500])
