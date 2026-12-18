# fixture 948: A-store-outerread a:::b->a::::b
proc p_948 {} {set a:::b 3; return}
p_948
if {[catch {set v $a::::b} r]} {puts "ERR: $r"} else {puts "OK: $r"}
puts @@FXEND_948@@
