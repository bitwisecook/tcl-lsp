# fixture 1019: A-store-directread ::::a::b->a::::b
proc p_1019 {} {set ::::a::b 3; puts $a::::b}
if {[catch {p_1019} r]} {puts "ERR: $r"} else {puts "OK: $r"}
puts @@FXEND_1019@@
