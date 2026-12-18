# fixture 986: A-store-directread ::a::b->::a::b
proc p_986 {} {set ::a::b 3; puts $::a::b}
if {[catch {p_986} r]} {puts "ERR: $r"} else {puts "OK: $r"}
puts @@FXEND_986@@
