proc p {c} {set r 0; set n 0; while {$n < 1 ? 1 : [set r 3]} {incr n; if {$n > 3} break}; puts "$n $r"}
p 0
