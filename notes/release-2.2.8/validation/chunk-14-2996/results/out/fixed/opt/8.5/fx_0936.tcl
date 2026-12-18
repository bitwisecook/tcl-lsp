# fixture 936: A-store-outerread a::b->::a:::b
proc p_936 {} {; return}
p_936
if {[catch {set v $::a:::b} r]} {puts "ERR: $r"} else {puts "OK: $r"}
puts @@FXEND_936@@
