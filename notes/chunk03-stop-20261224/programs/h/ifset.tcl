proc p {c} {set x [expr {$c*2}]; if {$c} {if {[set x 9] > 5} {puts "x=$x"} else {puts "y=$x"}} else {puts none}}
p 1
p 0
p 3
