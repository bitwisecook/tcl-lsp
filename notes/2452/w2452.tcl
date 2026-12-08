proc p {} { set i 0; while {$i < 10} {incr i -1} }
proc q {} { set i 0; set n 10; while {$i < $n} {incr i -1} }
proc r {} { set i 0; set s -1; while {$i < 10} {incr i $s} }
proc t {} { set n 10; set s -1; for {set i 0} {$n > $i} {incr i $s} {} }
proc u {n} { set i 0; while {$i < $n} {incr i -1} }
