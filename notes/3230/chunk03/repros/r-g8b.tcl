proc p {x} {set n 41; if {$x} {set q [catch {set y [incr n]}]; puts $n$q}}
p 0
p 1
