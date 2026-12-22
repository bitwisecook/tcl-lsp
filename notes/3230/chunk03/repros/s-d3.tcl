rename incr plus
proc p {x} {set n 41; if {$x} {puts $n}; if {[plus n]} {puts yes}}
p 0
p 1
