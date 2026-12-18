# fixture 937: A-store-quotedread a::b->::::a::b
proc p_937 {} {set a::b 3; if 1 "puts \$::::a::b"}
if {[catch {p_937} r]} {puts "ERR: $r"} else {puts "OK: $r"}
puts @@FXEND_937@@
