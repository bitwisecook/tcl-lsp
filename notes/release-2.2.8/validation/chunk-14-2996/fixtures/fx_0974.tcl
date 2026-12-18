# fixture 974: A-store-directread a::::b->::::a::b
proc p_974 {} {set a::::b 3; puts $::::a::b}
if {[catch {p_974} r]} {puts "ERR: $r"} else {puts "OK: $r"}
puts @@FXEND_974@@
