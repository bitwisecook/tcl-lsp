# fixture 926: A-store-directread a::b->a:::b
proc p_926 {} {set a::b 3; puts $a:::b}
if {[catch {p_926} r]} {puts "ERR: $r"} else {puts "OK: $r"}
puts @@FXEND_926@@
