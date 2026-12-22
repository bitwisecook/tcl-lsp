proc p {x} {set n 41; if {$x} {switch -regexp -- $x {1 {set y [incr n]; puts $n}}}}
p 0
p 1
