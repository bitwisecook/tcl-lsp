rename incr plus
proc p {x} {switch -regexp -- $x {. {set n 41; if {[plus n]} {puts $n}}}}
p 0
p 1
