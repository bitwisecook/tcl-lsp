# fixture 1020: A-store-outerread ::::a::b->a::::b
proc p_1020 {} {set ::::a::b 3; return}
p_1020
if {[catch {set v $a::::b} r]} {puts "ERR: $r"} else {puts "OK: $r"}
puts @@FXEND_1020@@
