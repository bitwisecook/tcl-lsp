rename incr plus
proc p {x} {set n -1; if {$x} {puts $n}; while {[plus n]} {puts loop; break}}
p 0
p 1
