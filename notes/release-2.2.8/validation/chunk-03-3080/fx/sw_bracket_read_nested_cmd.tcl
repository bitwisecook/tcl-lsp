proc p {y} {set r 5; switch -- $y {a - b {set r 9} default {set s [expr {$r + [string length $r]}]; puts $s}}; puts done}
p a
p z
