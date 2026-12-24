import sys;sys.path.insert(0,'../w299');import val,os
B={'dead':'set k 35; return z; set k 6','deadn':'return z; puts x','ifr':'if {$k eq 1} {return z}; set k 6','ifrs':'set k 5; if {$k == 5} {return $k}; set k 6','loopr':'foreach i {1 2} {if {$i==2} {return $i}}; set k 9','last':'set k 5; return z','retv':'set k 5; return $k; set k 7','err':'set k 5; error E; set k 7','brk':'set k 5; break; set k 7','cnt':'set k 5; continue; set k 7','swr':'switch $k 1 {return s}; set k 6','ce':'set k 2; return -code error q; set k 3'}
F={'upd1':'dict update d k k {%s}','upd2':'dict update d k k o n {%s}','with':'dict with d {%s}','with2':'dict with d in {%s}','updl':'foreach q {1 2} {dict update d k k {%s}}; lappend ::log a','updc':'catch {dict update d k k {%s}} m; lappend ::log $m','nest':'dict update d k k {dict update d o o {%s}}','for':'dict for {a b} {x 1 y 2} {set k 1; %s}','map':'set z [dict map {a b} {x 1 y 2} {set k 1; %s}]; return $z','tr':'try {dict update d k k {%s}} finally {lappend ::log f}'}
n=0;tot={}
for v in sys.argv[2:]:
  for f,y in F.items():
    for b,x in B.items():
      if v=='8.5' and f in('map','tr'):continue
      d='{in {k 1} o 2}' if f=='with2' else '{k 1 o 2}'
      a='q.tcl';open(a,'w').write('set log {}\nproc p {} {global d; %s}\nset d %s\nputs [catch p m]:$m:$d:$log\n'%(y%x,d))
      w=val.run(['tclsh'+v,a]);n+=1
      for s in sys.argv[1].split(','):
        g=val.run(['../w71/tclvm-'+s,'--tcl-version',v,a]);tot[s]=tot.get(s,0)+(g==w)
        if g!=w:print(v,s,f,b,'want',w[:50],'got',g[:70])
print(n,tot)
