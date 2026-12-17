proc pa {n k} {upvar 1 $n v; incr v; if {$k > 0} {pb $n [expr {$k-1}]}}
proc pb {n k} {upvar 1 $n v; incr v 10; if {$k > 0} {pa $n [expr {$k-1}]}}
proc c {} {pa ::g 2}
set g 1
c
puts $g
