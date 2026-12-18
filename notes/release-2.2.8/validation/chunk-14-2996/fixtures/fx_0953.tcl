# fixture 953: A-store-directread a:::b->::a:::b
proc p_953 {} {set a:::b 3; puts $::a:::b}
if {[catch {p_953} r]} {puts "ERR: $r"} else {puts "OK: $r"}
puts @@FXEND_953@@
