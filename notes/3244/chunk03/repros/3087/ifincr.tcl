proc p {c} {set x [expr {$c*2}]; if {$c} {if {[incr x] > 5} {puts big} else {puts "x=$x"}} else {puts none}}
p 1
p 0
p 3
