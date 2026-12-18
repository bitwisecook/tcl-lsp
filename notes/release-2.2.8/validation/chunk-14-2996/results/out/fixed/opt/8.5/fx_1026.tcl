# fixture 1026: A-store-outerread ::::a::b->::a:::b
proc p_1026 {} {set ::::a::b 3; return}
p_1026
if {[catch {set v $::a:::b} r]} {puts "ERR: $r"} else {puts "OK: $r"}
puts @@FXEND_1026@@
