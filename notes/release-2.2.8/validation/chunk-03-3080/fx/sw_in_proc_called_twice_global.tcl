set g 0
proc p {y} {global g; switch -- $y {a - b {set g 1} default {incr g 5}}}
p z
puts $g
p a
puts $g
