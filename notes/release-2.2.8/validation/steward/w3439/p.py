import sys;sys.path.insert(0,'../w299');import val
P={}
W={'set':'set a($i) 1','incr':'incr a($i)','app':'append a($i) x','lap':'lappend a($i) x','pre':'set a(p$i) 1','two':'set a($i,$i) 1','cmd':'set a([expr {$i}]) 1','val':'set a(k) $i','uns':'catch {unset a($i)}','rd':'set z $a($i)'}
A={'ow':'set i 2; puts $i','end':'','un':'unset i','inc':'incr i; puts $i','loop':'foreach i {5} {puts $i}'}
for w,x in W.items():
  for t,y in A.items():
    b=f'array set a {{1 1}}; set i 1; {x}; {y}\nputs [lsort [array get a]]'
    P[f'{w}.{t}.proc']=f'proc p {{}} {{{b}}}\np'
    P[f'{w}.{t}.top']=b
    P[f'{w}.{t}.arg']=f'proc p {{n}} {{array set a {{1 1}}; set i $n; {x}; {y}\nputs [lsort [array get a]]}}\np 1'
val.go(P,sys.argv[1:-1],(sys.argv[-1],))
