# fixture 1013: A-store-directread ::::a::b->a::b
proc p_1013 {} {set ::::a::b 3; puts $a::b}
if {[catch {p_1013} r]} {puts "ERR: $r"} else {puts "OK: $r"}
puts @@FXEND_1013@@
