# fixture 969: A-store-outerread a::::b->::a::b
proc p_969 {} {set a::::b 3; return}
p_969
if {[catch {set v $::a::b} r]} {puts "ERR: $r"} else {puts "OK: $r"}
puts @@FXEND_969@@
