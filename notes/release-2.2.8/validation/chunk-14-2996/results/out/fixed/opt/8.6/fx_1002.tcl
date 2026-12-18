# fixture 1002: A-store-outerread ::a:::b->a::::b
proc p_1002 {} {set ::a:::b 3; return}
p_1002
if {[catch {set v $a::::b} r]} {puts "ERR: $r"} else {puts "OK: $r"}
puts @@FXEND_1002@@
