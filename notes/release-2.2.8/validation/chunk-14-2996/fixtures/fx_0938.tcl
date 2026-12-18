# fixture 938: A-store-directread a::b->::::a::b
proc p_938 {} {set a::b 3; puts $::::a::b}
if {[catch {p_938} r]} {puts "ERR: $r"} else {puts "OK: $r"}
puts @@FXEND_938@@
