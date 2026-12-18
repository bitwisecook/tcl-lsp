# fixture 933: A-store-outerread a::b->::a::b
proc p_933 {} {set a::b 3; return}
p_933
if {[catch {set v $::a::b} r]} {puts "ERR: $r"} else {puts "OK: $r"}
puts @@FXEND_933@@
