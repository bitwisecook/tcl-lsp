# fixture 1028: A-store-directread ::::a::b->::::a::b
proc p_1028 {} {set ::::a::b 3; puts $::::a::b}
if {[catch {p_1028} r]} {puts "ERR: $r"} else {puts "OK: $r"}
puts @@FXEND_1028@@
