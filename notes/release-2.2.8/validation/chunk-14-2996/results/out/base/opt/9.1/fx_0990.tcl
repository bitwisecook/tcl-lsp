# fixture 990: A-store-outerread ::a::b->::a:::b
proc p_990 {} {set ::a::b 3; return}
p_990
if {[catch {set v $::a:::b} r]} {puts "ERR: $r"} else {puts "OK: $r"}
puts @@FXEND_990@@
