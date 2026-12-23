proc p {c} {set a(k) $c; set x $a(k); if {$c} {puts [incr a(k)]; puts "x=$x"}}
p 1
p 0
p 3
