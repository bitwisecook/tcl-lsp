# fixture 968: A-store-directread a::::b->::a::b
proc p_968 {} {set a::::b 3; puts $::a::b}
if {[catch {p_968} r]} {puts "ERR: $r"} else {puts "OK: $r"}
puts @@FXEND_968@@
