proc p {c} {set x $c; if {$c} {puts "x=$x"; puts [incr c]}}
p 1
p 0
p 3
