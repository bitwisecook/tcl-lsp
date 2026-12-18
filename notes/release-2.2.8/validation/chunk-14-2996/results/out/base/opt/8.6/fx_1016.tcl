# fixture 1016: A-store-directread ::::a::b->a:::b
proc p_1016 {} {set ::::a::b 3; puts $a:::b}
if {[catch {p_1016} r]} {puts "ERR: $r"} else {puts "OK: $r"}
puts @@FXEND_1016@@
