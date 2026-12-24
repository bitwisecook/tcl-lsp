import sys;sys.path.insert(0,'../w299');import val
P={}
R={'incr':'set t 1; incr t [expr {$v eq "abc"}]; puts $t','incrq':'set t 1; incr t [expr {$v eq {abc}}]; puts $t','fe':'foreach q [expr {$v eq "abc"}] {puts $q}','incn':'set t 1; incr t [expr {$v ne "x" ? 2 : 3}]; puts $t','len':'set t 1; incr t [string length $v]; puts $t','felist':'foreach q [list $v] {puts $q}','set':'set t [expr {$v eq "abc"}]; puts $t','app':'set t a; append t [expr {$v eq "abc"}]; puts $t','lap':'set t a; lappend t [expr {$v eq "abc"}]; puts $t','num':'set t 1; incr t [expr {[string length $v]*2}]; puts $t','bare':'set t 1; incr t $v2; puts $t','idx':'set t 1; incr t [expr {[lindex {1 2} 0]+[string length $v]}]; puts $t','fe2':'foreach a [expr {$v eq "abc"}] b {1} {puts $a$b}','puts':'puts [expr {$v eq "abc"}]','ret':'if {[expr {$v eq "abc"}]} {puts y}'}
A={'ow':'set v 5; puts $v','end':'','loop':'foreach v {5} {puts $v}'}
for r,x in R.items():
  for a,y in A.items():
    for s,z in {'lit':'set v abc','arg':'set v $n'}.items():
      b=f'{z}; set v2 3; {x}; {y}'
      P[f'{r}.{a}.{s}.proc']=f'proc p {{n}} {{{b}}}\np abc'
      if s=='lit':P[f'{r}.{a}.top']=b
val.go(P,sys.argv[1:-1],(sys.argv[-1],))
