# fixture 975: A-store-outerread a::::b->::::a::b
proc p_975 {} {set a::::b 3; return}
p_975
if {[catch {set v $::::a::b} r]} {puts "ERR: $r"} else {puts "OK: $r"}
puts @@FXEND_975@@
