# fixture 942: A-store-outerread a:::b->a::b
proc p_942 {} {set a:::b 3; return}
p_942
if {[catch {set v $a::b} r]} {puts "ERR: $r"} else {puts "OK: $r"}
puts @@FXEND_942@@
