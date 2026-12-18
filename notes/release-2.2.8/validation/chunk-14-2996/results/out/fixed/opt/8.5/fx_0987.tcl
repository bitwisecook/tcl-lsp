# fixture 987: A-store-outerread ::a::b->::a::b
proc p_987 {} {set ::a::b 3; return}
p_987
if {[catch {set v $::a::b} r]} {puts "ERR: $r"} else {puts "OK: $r"}
puts @@FXEND_987@@
