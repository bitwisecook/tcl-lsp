# fixture 935: A-store-directread a::b->::a:::b
proc p_935 {} {set a::b 3; puts $::a:::b}
if {[catch {p_935} r]} {puts "ERR: $r"} else {puts "OK: $r"}
puts @@FXEND_935@@
