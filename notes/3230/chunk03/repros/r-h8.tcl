proc p {x} {set n -1; if {$x} {set y [incr n]; puts $y}; while {[incr n]} {puts loop; break}}
p 0
p 1
