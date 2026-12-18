# fixture 941: A-store-directread a:::b->a::b
proc p_941 {} {set a:::b 3; puts $a::b}
if {[catch {p_941} r]} {puts "ERR: $r"} else {puts "OK: $r"}
puts @@FXEND_941@@
