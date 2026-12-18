# fixture 984: A-store-outerread ::a::b->a::::b
proc p_984 {} {set ::a::b 3; return}
p_984
if {[catch {set v $a::::b} r]} {puts "ERR: $r"} else {puts "OK: $r"}
puts @@FXEND_984@@
