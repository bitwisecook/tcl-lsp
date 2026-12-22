proc p {x} {switch -glob -- $x {* {set n 41; if {[incr n]} {puts $n}}}}
p 0
p 1
