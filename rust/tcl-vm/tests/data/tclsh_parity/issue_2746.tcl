# #2746: Verify Tcl 9.0.5 leave and leavestep result preservation [open/null]
proc foo {} {return -code 0 -options {a b} hello}
proc show {} {catch foo m o; puts "[list $m] [expr {[dict exists $o a]?[dict get $o a]:{none}}] [dict get $o -code]"}
proc t args {expr {1+1}}
foreach op {leave leavestep enter enterstep} { trace add execution foo $op t; show; trace remove execution foo $op t }
proc bad {} {return -code error -errorcode {MY CODE} -errorinfo info oops}
proc show2 {} {catch bad m o; puts [list $m [dict get $o -errorcode] [dict get $o -errorinfo] $::errorCode]}
proc t2 args {catch {error inner i {IN NER}}; return zz}
foreach op {leave leavestep} { trace add execution bad $op t2; show2; trace remove execution bad $op t2 }
proc rm args {trace remove execution foo leave rm; puts rm; error gone}
trace add execution foo leave rm; puts [catch foo m]$m; show
proc rm2 args {trace remove execution foo leave rm2; puts rm2}
trace add execution foo leave rm2; trace add execution foo leave t; show; show; trace remove execution foo leave t
proc brk {} {return -code break bb}
trace add execution brk leave t; puts [catch brk m]$m
proc nest {} {foo; bad}
trace add execution nest leavestep {lappend ::log}
set log {}; catch nest m o; puts $m; puts $log; puts [dict get $o -errorcode]
proc ret {} {return -level 2 -code 7 seven}
proc w {} {ret; return no}
trace add execution ret leave t; puts [catch w m]$m
trace add execution w leavestep t; puts [catch w m]$m
