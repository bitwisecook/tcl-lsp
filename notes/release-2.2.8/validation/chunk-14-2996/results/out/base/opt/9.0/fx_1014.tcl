# fixture 1014: A-store-outerread ::::a::b->a::b
proc p_1014 {} {set ::::a::b 3; return}
p_1014
if {[catch {set v $a::b} r]} {puts "ERR: $r"} else {puts "OK: $r"}
puts @@FXEND_1014@@
