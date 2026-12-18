# fixture 1017: A-store-outerread ::::a::b->a:::b
proc p_1017 {} {set ::::a::b 3; return}
p_1017
if {[catch {set v $a:::b} r]} {puts "ERR: $r"} else {puts "OK: $r"}
puts @@FXEND_1017@@
