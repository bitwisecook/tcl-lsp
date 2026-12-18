# fixture 945: A-store-outerread a:::b->a:::b
proc p_945 {} {set a:::b 3; return}
p_945
if {[catch {set v $a:::b} r]} {puts "ERR: $r"} else {puts "OK: $r"}
puts @@FXEND_945@@
