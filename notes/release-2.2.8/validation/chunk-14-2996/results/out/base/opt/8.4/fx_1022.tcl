# fixture 1022: A-store-directread ::::a::b->::a::b
proc p_1022 {} {set ::::a::b 3; puts $::a::b}
if {[catch {p_1022} r]} {puts "ERR: $r"} else {puts "OK: $r"}
puts @@FXEND_1022@@
