# fixture 929: A-store-directread a::b->a::::b
proc p_929 {} {set a::b 3; puts $a::::b}
if {[catch {p_929} r]} {puts "ERR: $r"} else {puts "OK: $r"}
puts @@FXEND_929@@
