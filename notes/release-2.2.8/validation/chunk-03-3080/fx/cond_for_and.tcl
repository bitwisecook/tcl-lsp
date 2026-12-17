proc p {c} {set r 0; for {set i 0} {$i < 2 && [set r $c]} {incr i} {if {$i > 3} break}; puts "$i $r"}
p 1
p 0
