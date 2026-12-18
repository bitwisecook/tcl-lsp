# fixture 959: A-store-directread a::::b->a::b
proc p_959 {} {set a::::b 3; puts $a::b}
if {[catch {p_959} r]} {puts "ERR: $r"} else {puts "OK: $r"}
puts @@FXEND_959@@
