# fixture 993: A-store-outerread ::a::b->::::a::b
proc p_993 {} {set ::a::b 3; return}
p_993
if {[catch {set v $::::a::b} r]} {puts "ERR: $r"} else {puts "OK: $r"}
puts @@FXEND_993@@
