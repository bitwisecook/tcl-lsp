# fixture 989: A-store-directread ::a::b->::a:::b
proc p_989 {} {set ::a::b 3; puts $::a:::b}
if {[catch {p_989} r]} {puts "ERR: $r"} else {puts "OK: $r"}
puts @@FXEND_989@@
