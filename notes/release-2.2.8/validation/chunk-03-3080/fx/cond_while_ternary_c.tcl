proc p {c} {set r 0; set n 0; while {$c ? ($n < 2) : [set r 3]} {incr n; if {$n > 3} break}; puts "$n $r"}
p 1
p 0
