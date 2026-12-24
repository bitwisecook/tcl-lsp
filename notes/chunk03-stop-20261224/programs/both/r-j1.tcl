rename incr plus
proc p {x} {set n 41; if {$x} {set y [plus n]; puts $y}; catch {if {[info exists n]} {puts e}}}
p 0
p 1
