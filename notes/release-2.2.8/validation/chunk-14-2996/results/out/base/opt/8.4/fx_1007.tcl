# fixture 1007: A-store-directread ::a:::b->::a:::b
proc p_1007 {} {set ::a:::b 3; puts $::a:::b}
if {[catch {p_1007} r]} {puts "ERR: $r"} else {puts "OK: $r"}
puts @@FXEND_1007@@
