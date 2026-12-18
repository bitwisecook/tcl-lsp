# fixture 1004: A-store-directread ::a:::b->::a::b
proc p_1004 {} {set ::a:::b 3; puts $::a::b}
if {[catch {p_1004} r]} {puts "ERR: $r"} else {puts "OK: $r"}
puts @@FXEND_1004@@
