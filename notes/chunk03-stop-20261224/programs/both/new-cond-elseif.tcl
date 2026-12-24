rename incr plus
proc p {x} {set n 41; if {$x} {puts a} elseif {[plus n] > 0} {puts b}; puts $n}
p 0
