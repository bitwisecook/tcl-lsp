rename incr plus
proc p {x} {set n 41; if {$x} {puts [plus n 2]} elseif {[plus n 3]} {puts $n}}
p 0
p 1
