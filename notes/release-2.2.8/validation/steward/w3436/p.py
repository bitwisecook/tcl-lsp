import sys;sys.path.insert(0,'../w299');import val,os,subprocess
P={}
W={'up0':'proc f {} {upvar 0 ::n m; set m 7}','up0a':'proc f {} {upvar 0 ::n m; incr m}','uph':'proc f {} {upvar #0 n m; set m 7}','uphq':'proc f {} {upvar #0 ::n m; incr m}','glo':'proc f {} {global n; set n 7}','var':'namespace eval a {variable v 0; proc f {} {upvar 0 ::n m; set m 7}}\nproc f {} {a::f}','nsv':'proc f {} {namespace upvar :: n m; set m 7}','ret':'proc f {} {upvar #0 n m; set m 7; return 0}'}
C={'st':'f','ifc':'if {[catch {f}]} {puts err}','ifcm':'if {[catch {f} e]} {puts $e}','setc':'set rc [catch {f} e]','cat':'catch {f}','sub':'set z [f]','cond':'if {[f] > 3} {puts big}','wh':'while {[f] < 3} {puts x; break}','ex':'set z [expr {[f]+1}]'}
for a,x in W.items():
  for c,y in C.items():
    P[f'{a}.{c}.top']=f'{x}\nset n 1\n{y}\nputs $n'
    P[f'{a}.{c}.proc']=f'{x}\nproc p {{}} {{global n; set n 1; {y}; puts $n}}\np'
val.go(P,sys.argv[1:-1],(sys.argv[-1],))
