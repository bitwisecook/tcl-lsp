# fixture 981: A-store-outerread ::a::b->a:::b
proc p_981 {} {set ::a::b 3; return}
p_981
if {[catch {set v $a:::b} r]} {puts "ERR: $r"} else {puts "OK: $r"}
puts @@FXEND_981@@
