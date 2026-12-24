proc p {c} {set x [expr {$c*2}]; if {$c == 7} {puts seven} elseif {$c} {if {[set x 9] > 5} {puts "x=$x"}}}
p 1
p 0
p 3
