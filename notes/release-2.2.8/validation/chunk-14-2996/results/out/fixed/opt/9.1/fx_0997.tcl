# fixture 997: A-store-quotedread ::a:::b->a:::b
proc p_997 {} {set ::a:::b 3; if 1 "puts \$a:::b"}
if {[catch {p_997} r]} {puts "ERR: $r"} else {puts "OK: $r"}
puts @@FXEND_997@@
