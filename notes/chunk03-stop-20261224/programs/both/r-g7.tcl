rename incr plus
proc p {x} {set n 41; if {$x} {catch {set y [plus n]; puts $n; error x}}}
p 0
p 1
