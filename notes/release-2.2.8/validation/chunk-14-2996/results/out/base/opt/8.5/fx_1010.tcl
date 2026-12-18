# fixture 1010: A-store-directread ::a:::b->::::a::b
proc p_1010 {} {set ::a:::b 3; puts $::::a::b}
if {[catch {p_1010} r]} {puts "ERR: $r"} else {puts "OK: $r"}
puts @@FXEND_1010@@
