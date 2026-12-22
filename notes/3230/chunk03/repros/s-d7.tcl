rename incr plus
proc p {x} {set n 41; if {$x} {return [plus n]} else {puts $n}}
p 0
p 1
