import sys,os;sys.path.insert(0,'../w299');import val
V=sys.argv[-1];old=V in('8.4','8.5')
P={}
# scripts that write/read n;  each used through a wrapper in a substitution
B={'set':'set n 5','inc':'incr n','app':'append n x','maybe':'if {$f} {set n 5}','rd':'set z $n','rdx':'set z [expr {$n}]','un':'unset n; set n 8','two':'set n 5; set n','gl':'global g; set g $n; set n 6','err':'set n 5; error E','ret':'set n 5; break'}
W={'if':'if 1 {%s}','ifv':'if {$t} {%s}','ife':'if {$f} {} else {%s}','wh':'while {[incr k] < 3} {%s}','fe':'foreach q {1 2} {%s}','for':'for {set i 0} {$i<2} {incr i} {%s}','ev':'eval {%s}','ti':'lindex [time {%s}] 1','ul':'uplevel 0 {%s}','sw':'switch a {a {%s}}','swl':'switch a a {%s}','ca':'catch {%s}','cav':'catch {%s} e','sub':'subst {[%s]}','cif':'catch {if {$t} {%s}}','evq':'eval "%s"','caif':'catch {foreach q {1 2} {%s}} e'}
if not old: W.update({'lm':'lmap q {1 2} {%s}','tr':'try {%s} on error m {set m}','trf':'try {%s} finally {set y 1}','dm':'dict for {a b} {x 1} {%s}'})
U={'word':'puts <[%s]>','cond':'if {[%s] eq "zz"} {puts c}','set':'set r [%s]; puts $r','expr':'puts [expr {[string length [%s]] > 0}]','nest':'puts [list a [%s]]','ret':'puts [string length [%s]]'}
A={'use':'puts $n','ow':'set n 1; puts $n','fold':'set m [expr {$n eq "41"}]; puts $m'}
for b,x in B.items():
  for w,y in W.items():
    if '"' in y and ('$' in x): continue
    if w=='sub' and ('{' in x): continue
    for u,z in U.items():
      for a,c in A.items():
        s=z.replace('%s',y.replace('%s',x))
        P[f'{b}.{w}.{u}.{a}']=f'set g 0\nproc p {{t f}} {{set n 41; set k 0; {s}; {c}}}\nputs [catch {{p 1 0}} m]:$m; puts $g'
g=os.environ.get('K')
if g:
    i,n=map(int,g.split('/'));P={k:v for j,(k,v) in enumerate(P.items()) if j%n==i}
if __name__=='__main__':val.go(P,sys.argv[1:-1],(V,))
