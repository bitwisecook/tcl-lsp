# fixture 963: A-store-outerread a::::b->a:::b
proc p_963 {} {; return}
p_963
if {[catch {set v $a:::b} r]} {puts "ERR: $r"} else {puts "OK: $r"}
puts @@FXEND_963@@
