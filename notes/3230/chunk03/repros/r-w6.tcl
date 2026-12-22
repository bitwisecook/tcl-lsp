rename incr plus
proc p {x} {set n 41; switch -regexp -- $x {1 {puts [plus n]}}; puts $n}
p 0
p 1
