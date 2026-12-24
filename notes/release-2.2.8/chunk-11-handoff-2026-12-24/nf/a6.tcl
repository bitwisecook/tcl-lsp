proc cmp {a b} {upvar 1 n n; incr n; string compare $a $b}
proc p {} {set n 0; puts [lsort -command cmp {b a}]; puts $n}
p
