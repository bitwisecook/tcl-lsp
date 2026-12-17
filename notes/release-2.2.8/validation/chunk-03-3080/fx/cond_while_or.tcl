proc p {c} {set r 0; set n 0; while {$n < 2 || [set r $c]} {incr n; if {$n > 3} break}; puts "$n $r"}
p 1
p 0
