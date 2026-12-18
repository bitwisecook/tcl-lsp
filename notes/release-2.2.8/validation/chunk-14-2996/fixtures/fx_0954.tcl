# fixture 954: A-store-outerread a:::b->::a:::b
proc p_954 {} {set a:::b 3; return}
p_954
if {[catch {set v $::a:::b} r]} {puts "ERR: $r"} else {puts "OK: $r"}
puts @@FXEND_954@@
