# fixture 966: A-store-outerread a::::b->a::::b
proc p_966 {} {; return}
p_966
if {[catch {set v $a::::b} r]} {puts "ERR: $r"} else {puts "OK: $r"}
puts @@FXEND_966@@
