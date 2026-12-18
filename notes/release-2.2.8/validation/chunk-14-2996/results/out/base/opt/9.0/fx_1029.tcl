# fixture 1029: A-store-outerread ::::a::b->::::a::b
proc p_1029 {} {set ::::a::b 3; return}
p_1029
if {[catch {set v $::::a::b} r]} {puts "ERR: $r"} else {puts "OK: $r"}
puts @@FXEND_1029@@
