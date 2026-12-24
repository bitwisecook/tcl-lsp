proc p {c} {set x $c; if {$c} {while {[incr c] < 5} {}; puts "x=$x"}}
p 1
p 0
p 3
