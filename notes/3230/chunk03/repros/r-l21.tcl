proc p {x} {set n 1; if {$x} {puts $n}; set y [lassign {1 2} n]; puts $y}
p 0
p 1
