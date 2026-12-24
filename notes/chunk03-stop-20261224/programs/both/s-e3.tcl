rename incr plus
proc p {x} {set n 41; if {$x} {foreach i [list [plus n] 2] {puts $i}; puts $n}}
p 0
p 1
