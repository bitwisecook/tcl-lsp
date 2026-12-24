proc p {c} {set x $c; if {$c} {unset c; puts "x=$x"}}
p 1
p 0
p 3
