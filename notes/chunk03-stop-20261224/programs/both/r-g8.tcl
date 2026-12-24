rename incr plus
proc p {x} {set n 41; if {$x} {set q [catch {set y [plus n]}]; puts $n$q}}
p 0
p 1
