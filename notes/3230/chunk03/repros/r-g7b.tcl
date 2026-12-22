proc p {x} {set n 41; if {$x} {catch {set y [incr n]; puts $n; error x}}}
p 0
p 1
