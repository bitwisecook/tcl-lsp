rename incr plus
proc p {x} {set n 41; if {$x} {switch -regexp -- $x {1 {set y [plus n]; puts $n}}}}
p 0
p 1
