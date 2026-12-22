rename incr plus
proc p {x} {set n 41; switch [plus n] {42 {puts $n}}}
p 0
p 1
