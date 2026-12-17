proc p {c} {set r 0; for {set i 0} {$c ? $i < 2 : [set r 4]} {incr i} {if {$i > 3} break}; puts "$i $r"}
p 1
p 0
