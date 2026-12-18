# fixture 992: A-store-directread ::a::b->::::a::b
proc p_992 {} {set ::a::b 3; puts $::::a::b}
if {[catch {p_992} r]} {puts "ERR: $r"} else {puts "OK: $r"}
puts @@FXEND_992@@
