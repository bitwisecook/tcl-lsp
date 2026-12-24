proc p {c} {set x $c; if {$c} {catch {incr c} c; puts "x=$x"}}
p 1
p 0
p 3
