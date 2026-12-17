proc p {c} {set r 0; if {$c || [set r 1]} {puts $r}}
p 1
p 0
proc q {c} {set r 0; if {$c && [set r 1]} {}; puts $r}
q 0
q 1
proc t {c} {set r 0; set x [expr {$c ? 5 : [set r 2]}]; puts "$x $r"}
t 1
t 0
