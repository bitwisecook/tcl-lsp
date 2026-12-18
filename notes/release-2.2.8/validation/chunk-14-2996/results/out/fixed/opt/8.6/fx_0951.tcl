# fixture 951: A-store-outerread a:::b->::a::b
proc p_951 {} {; return}
p_951
if {[catch {set v $::a::b} r]} {puts "ERR: $r"} else {puts "OK: $r"}
puts @@FXEND_951@@
