proc p {c} {set x $c; if {$c} {puts [eval {set c 9}]; puts "x=$x"}}
p 1
p 0
p 3
