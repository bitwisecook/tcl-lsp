# fixture 930: A-store-outerread a::b->a::::b
proc p_930 {} {set a::b 3; return}
p_930
if {[catch {set v $a::::b} r]} {puts "ERR: $r"} else {puts "OK: $r"}
puts @@FXEND_930@@
