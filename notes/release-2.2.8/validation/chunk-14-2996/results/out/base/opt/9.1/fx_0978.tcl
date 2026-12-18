# fixture 978: A-store-outerread ::a::b->a::b
proc p_978 {} {set ::a::b 3; return}
p_978
if {[catch {set v $a::b} r]} {puts "ERR: $r"} else {puts "OK: $r"}
puts @@FXEND_978@@
