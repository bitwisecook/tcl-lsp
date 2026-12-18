# fixture 1011: A-store-outerread ::a:::b->::::a::b
proc p_1011 {} {set ::a:::b 3; return}
p_1011
if {[catch {set v $::::a::b} r]} {puts "ERR: $r"} else {puts "OK: $r"}
puts @@FXEND_1011@@
