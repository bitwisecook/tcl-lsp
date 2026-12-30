proc run {c a b op} {uplevel 1 [list expr $c]; expr $c}
proc main {} {set x 5
 trace add variable ::tv write {run {[uplevel 1 {set x 9}]}}
 set ::tv 1
 if {$x == 5} {puts still} else {puts changed}}
main
