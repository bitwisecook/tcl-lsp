# fixture 957: A-store-outerread a:::b->::::a::b
proc p_957 {} {set a:::b 3; return}
p_957
if {[catch {set v $::::a::b} r]} {puts "ERR: $r"} else {puts "OK: $r"}
puts @@FXEND_957@@
