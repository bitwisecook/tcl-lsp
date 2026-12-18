# fixture 932: A-store-directread a::b->::a::b
proc p_932 {} {set a::b 3; puts $::a::b}
if {[catch {p_932} r]} {puts "ERR: $r"} else {puts "OK: $r"}
puts @@FXEND_932@@
