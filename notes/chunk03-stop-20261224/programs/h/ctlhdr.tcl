proc p {c} {set x [expr {$c*2}]; if {$c} {if {[string length $c] > 0} {puts "x=$x"}}}
p 1
p 0
p 3
