proc p {x} {set n -1; if {$x} {puts $n}; while {[incr n]} {puts loop; break}}
p 0
p 1
