proc p {n} {for {set i 0} {$i<$n} {incr i} {lappend l $i}; llength $l}
proc q {n} {for {set i 0} {$i<$n} {incr i} {lappend a(x) $i}; llength $a(x)}
p 100; q 100
foreach n {2000 20000 80000} {puts "$n [format %.2f [expr {[lindex [time {p $n} 3] 0]/double($n)}]] [format %.2f [expr {[lindex [time {q $n} 3] 0]/double($n)}]]"}
