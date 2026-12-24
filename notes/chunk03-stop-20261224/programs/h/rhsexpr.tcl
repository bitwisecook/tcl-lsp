proc p {c} {set x [expr {$c*2}]; if {$c} {if {[set c 9] > 1} {puts "x=$x"}}}
p 1
p 0
p 3
