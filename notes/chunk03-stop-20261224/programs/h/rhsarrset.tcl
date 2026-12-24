proc p {c} {set a(k) $c; set x $a(k); if {$c} {puts [array set a {k 9}]; puts "x=$x"}}
p 1
p 0
p 3
