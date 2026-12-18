# fixture 998: A-store-directread ::a:::b->a:::b
proc p_998 {} {set ::a:::b 3; puts $a:::b}
if {[catch {p_998} r]} {puts "ERR: $r"} else {puts "OK: $r"}
puts @@FXEND_998@@
