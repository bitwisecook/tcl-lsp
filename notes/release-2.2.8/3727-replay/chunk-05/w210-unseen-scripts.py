import subprocess,re,os,sys
from concurrent.futures import ThreadPoolExecutor
F={'evs':'eval $s','ev':'set r [eval $s]','cst':'catch $s','ca':'set rc [catch $s msg]','cai':'if {[catch $s err]} {puts f}','cap':'puts [catch $s]','sub':'append out [subst $t]','subs':'set out [subst $t]','subp':'puts [subst $t]','up':'set r [uplevel 0 $s]','ns':'set r [if 1 $s]','sw':'set r [switch a $w]','ti':'set r [time $s]','caq':'set rc [catch "$s" m]','cae':'set rc [catch {eval $s} m]','un':'set r [try $s]'}
W={'for':'foreach i {1 2} {\n%s\n}','wh':'set k 0\nwhile {$k<2} {\nincr k\n%s\n}','no':'%s','if':'if {$c} {\n%s\n}','fr':'for {set k 0} {$k<2} {incr k} {\n%s\n}'}
# before: nothing, or the read variable set then unset on every pass, or unset first
B={'n':('',''),'u':('unset -nocomplain total\n',''),'lu':('','unset -nocomplain total\n'),'ul':('','\nunset -nocomplain total')}
os.makedirs('p',exist_ok=True); L=[]
for f,x in F.items():
  for w,y in W.items():
    for b,(pre,ins) in B.items():
      body=(x+ins) if b=='ul' else ins+x
      for sc,cs in (('set','incr total'),('not','incr other')):
        src='proc run {s t w c} {\nset out {}\n'+pre+y%body+'\nputs $total\n}\nrun {%s} {[%s]} {a {%s}} 1\n'%(cs,cs,cs)
        n=f'{f}.{w}.{b}.{sc}'; open(f'p/{n}.tcl','w').write(src); L.append(n)
U={'c':'catch {unset total}','n':'unset -nocomplain total','i':'if {[info exists total]} {unset total}','t':'try {unset total} on error {} {}','cc':'catch {unset q total}','no':'puts hi'}
for f,x in F.items():
  for w in ('for','wh','fr'):
    for u,z in U.items():
      for sc,cs in (('set','incr total'),('not','incr other')):
        n=f'{f}.{w}.rb{u}.{sc}'; src='proc run {s t w c} {\nset out {}\n'+W[w]%(z+'\nputs $total\n'+x)+'\n}\nrun {%s} {[%s]} {a {%s}} 1\n'%(cs,cs,cs)
        open(f'p/{n}.tcl','w').write(src); L.append(n)
# 'rb'
def w210(b): 
    out=subprocess.run([f'/tmp/steward/bin/tcl-{b}','diag','--dialect','tcl8.6']+[f'p/{n}.tcl' for n in L if n.endswith('.set')],capture_output=True,text=True).stdout
    return {m[1][:-4] for m in re.finditer(r"/p/([a-z.]+)\.tcl:\d+:\d+: \S+ +W210 .*'total'",out)}
def bad(n): return 'no such variable' in subprocess.run(['tclsh8.6',f'p/{n}.tcl'],capture_output=True,text=True,stdin=subprocess.DEVNULL).stderr
with ThreadPoolExecutor(4) as e: R=dict(zip(L,e.map(bad,L)))
G=sorted({n[:-4] for n in L}); T={n:('A' if R[n+'.set'] else 'S') for n in G}
new,old=sys.argv[1:3]; a,b=w210(new),w210(old)
for t in 'AS':
    print(t,sum(T[n]==t for n in G),'NEW',sorted(n for n in a-b if T[n]==t)); print('  LOST',sorted(n for n in b-a if T[n]==t)); print('  warned both',len([n for n in a&b if T[n]==t]), 'silent',sorted(n for n in G if n not in a and T[n]==t) if t=='A' else '')
