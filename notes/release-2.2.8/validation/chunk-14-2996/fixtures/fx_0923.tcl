# fixture 923: A-store-directread a::b->a::b
proc p_923 {} {set a::b 3; puts $a::b}
if {[catch {p_923} r]} {puts "ERR: $r"} else {puts "OK: $r"}
puts @@FXEND_923@@
