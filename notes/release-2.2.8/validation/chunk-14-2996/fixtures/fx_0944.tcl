# fixture 944: A-store-directread a:::b->a:::b
proc p_944 {} {set a:::b 3; puts $a:::b}
if {[catch {p_944} r]} {puts "ERR: $r"} else {puts "OK: $r"}
puts @@FXEND_944@@
