proc p {c} {set x [expr {$c*2}]; if {$c} {if {$c == 7} {puts seven} elseif {[incr x] > 5} {puts "x=$x"} else {puts "y=$x"}}}
p 1
p 0
p 3
