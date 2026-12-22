proc p {x} {switch -regexp -- $x {. {set n 41; if {[incr n]} {puts $n}}}}
p 0
p 1
