# ren3.py server V: rename a command that a loop defines (element is the whole name, a part, a namespace)
import sys;V=sys.argv[2];sys.argv=[sys.argv[0],sys.argv[1],V]
import ren;from ren import *
D='namespace eval a {}; namespace eval b {}\n'
T={'l1':({'main.tcl':'foreach helper {p1 p2} {proc $helper {} {return hit$::k}}\nset k 1\nputs [p1][p2]\n'},'p1'),
'l2':({'main.tcl':D+'foreach n {a b} {proc ${n}::work {} {return hit[namespace current]}}\nputs [a::work][b::work]\n'},'work'),
'l3':({'main.tcl':D+'foreach n {work other} {proc a::$n {} {return hit[namespace current]}}\nputs [a::work][a::other]\n'},'work'),
'l4':({'main.tcl':'foreach n {work other} {proc x_$n {} {return hit}}\nputs [x_work][x_other]\n'},'x_work'),
'l5':({'main.tcl':'foreach {n v} {work 1 other 2} {proc $n {} [list return $v]}\nputs [work][other]\n'},'work'),
'l6':({'main.tcl':'foreach n {work other} {proc $n {} {return hit}; puts $n}\nputs [work][other]\n'},'work'),
'l7':({'main.tcl':'foreach n {work other} {\n    proc $n {} {return hit}\n    proc ${n}_b {} {return b}\n}\nputs [work][other][work_b]\n'},'work'),
'l8':({'main.tcl':'foreach n {::work other} {proc $n {} {return hit}}\nputs [work][other][::work]\n'},'work'),
'l9':({'main.tcl':D+'foreach n {a::work b::work} {proc $n {} {return hit[namespace current]}}\nputs [a::work][b::work]\n'},'work')}
ren.T=T
K=[(n,f,m.start()+1,mode) for n,(F,w) in T.items() for f in F for m in re.finditer(r'\b%s\b'%w,F[f]) for mode in ('warm',)]
with ThreadPoolExecutor(4) as e:
    for k,r,d in e.map(one,K):print(ren.b,k[0],k[2],r,str(d)[:110])
