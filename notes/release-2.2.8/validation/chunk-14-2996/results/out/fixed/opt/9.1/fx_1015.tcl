# fixture 1015: A-store-quotedread ::::a::b->a:::b
proc p_1015 {} {set ::::a::b 3; if 1 "puts \$a:::b"}
if {[catch {p_1015} r]} {puts "ERR: $r"} else {puts "OK: $r"}
puts @@FXEND_1015@@
