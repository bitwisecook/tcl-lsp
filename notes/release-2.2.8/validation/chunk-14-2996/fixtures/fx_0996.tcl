# fixture 996: A-store-outerread ::a:::b->a::b
proc p_996 {} {set ::a:::b 3; return}
p_996
if {[catch {set v $a::b} r]} {puts "ERR: $r"} else {puts "OK: $r"}
puts @@FXEND_996@@
