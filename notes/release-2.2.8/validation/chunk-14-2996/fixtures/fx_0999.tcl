# fixture 999: A-store-outerread ::a:::b->a:::b
proc p_999 {} {set ::a:::b 3; return}
p_999
if {[catch {set v $a:::b} r]} {puts "ERR: $r"} else {puts "OK: $r"}
puts @@FXEND_999@@
