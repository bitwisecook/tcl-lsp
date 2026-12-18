# fixture 947: A-store-directread a:::b->a::::b
proc p_947 {} {set a:::b 3; puts $a::::b}
if {[catch {p_947} r]} {puts "ERR: $r"} else {puts "OK: $r"}
puts @@FXEND_947@@
