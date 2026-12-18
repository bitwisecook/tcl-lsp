# fixture 962: A-store-directread a::::b->a:::b
proc p_962 {} {; puts $a:::b}
if {[catch {p_962} r]} {puts "ERR: $r"} else {puts "OK: $r"}
puts @@FXEND_962@@
