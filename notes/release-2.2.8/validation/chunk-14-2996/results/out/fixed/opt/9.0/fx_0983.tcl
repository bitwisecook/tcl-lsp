# fixture 983: A-store-directread ::a::b->a::::b
proc p_983 {} {set ::a::b 3; puts $a::::b}
if {[catch {p_983} r]} {puts "ERR: $r"} else {puts "OK: $r"}
puts @@FXEND_983@@
