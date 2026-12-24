rename incr plus
proc p {x} {set n 41; if {$x} {puts [plus n]}; puts $n}
p 0
p 1
