proc p {c} {set x $c; if {$c} {set y [incr c]; puts "x=$x"}}
p 1
p 0
p 3
