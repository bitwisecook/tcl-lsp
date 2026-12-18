# fixture 950: A-store-directread a:::b->::a::b
proc p_950 {} {set a:::b 3; puts $::a::b}
if {[catch {p_950} r]} {puts "ERR: $r"} else {puts "OK: $r"}
puts @@FXEND_950@@
