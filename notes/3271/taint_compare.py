import subprocess,itertools,json,os
B='/tmp/claude-0/s/686306925273/scratchpad/bin/'; D='/tmp/claude-0/s/686306925273/scratchpad/tnt/'
src=['gets stdin a','set a [gets stdin]','set a [read stdin]','gets stdin a; set c $a']
use=['set b [string length $X]','set b $X','set b [list $X]','set b [string trim $X]','set b [expr {[string length $X] + 1}]','set b [llength $X]','append b $X','lappend b $X','lassign $X b','set b "x$X"','set b x[string length $X]','set b [string is integer $X]','incr b [string length $X]','regexp {a(.)} $X -> b','set b [string length $X]; set b $X','set b $X; set b [string length $X]','set b [lindex [split $X ,] 0]','set b [string range $X 0 [string length $X]]','set b [format %d $X]','scan $X %d b','set b {$X}','set d [string length $X]; set b $d','set d $X; set b $d','foreach b $X {}','dict set b k $X','regsub a $X {} b','set b [catch {eval $X}]']
order=['{s}; {u}','{u}; {s}']
hosts=['set r [if 1 {%s}]','puts [if $z {%s}]','set r [foreach i {1 2} {%s}]','if {[catch {%s}]} {return}','set r [eval {%s}]']
stmt=['if 1 {%s}','if $z {%s}','foreach i {1 2} {%s}','catch {%s}','eval {%s}']
P=[]
for s in src:
  for u in use:
    u=u.replace('$X','$c' if 'c $a' in s else '$a')
    for o in order:
      b=o.format(s=s,u=u)
      for h,t in zip(hosts,stmt):
        for w in (h,t): P.append(f'proc p {{z}} {{\nset a {{}}\nset c {{}}\nset b 0\n{w%b}\neval $b\n}}\np 1\n')
for i,p in enumerate(P): open(f'{D}{i:05}.tcl','w').write(p)
R={}
for b in ('m6','j2','j3'):
  R[b]=[]
  for k in range(0,len(P),200):
    q=subprocess.run([B+b,'diag','--json','--dialect','tcl8.6',*[f'{i:05}.tcl' for i in range(k,min(k+200,len(P)))]],cwd=D,capture_output=True)
    g={}
    for e in json.loads(q.stdout): g[e['file'].split('/')[-1]]=sum(x['code']=='T100' and x['line']==7-1+0 or (x['code']=='T100' and 'b' in x['message'] and x['line'] in(6,7)) for x in e['diagnostics'])
    R[b]+=[g.get(f'{i:05}.tcl',0) for i in range(k,min(k+200,len(P)))]
for b in R:
  fp=[i for i in range(0,len(P),2) if R[b][i]>R['m6'][i+1]]; fn=[i for i in range(0,len(P),2) if R[b][i]<R['m6'][i+1]]
  print(b,'pairs',len(P)//2,'extra vs statement',len(fp),'missing',len(fn))
  if b=='j3':
    for i in fp[:12]+[None]+fn[:12]: print('--' if i is None else P[i].split('\n')[4])
