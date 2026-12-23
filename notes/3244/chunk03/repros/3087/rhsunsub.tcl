proc p {c} {set x $c; if {$c} {puts [catch {unset c}]; puts "x=$x"}}
p 1
p 0
p 3
