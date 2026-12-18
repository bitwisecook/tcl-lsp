# fixture 971: A-store-directread a::::b->::a:::b
proc p_971 {} {; puts $::a:::b}
if {[catch {p_971} r]} {puts "ERR: $r"} else {puts "OK: $r"}
puts @@FXEND_971@@
