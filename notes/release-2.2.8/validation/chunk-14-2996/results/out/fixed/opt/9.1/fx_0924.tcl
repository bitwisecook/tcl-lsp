# fixture 924: A-store-outerread a::b->a::b
proc p_924 {} {; return}
p_924
if {[catch {set v $a::b} r]} {puts "ERR: $r"} else {puts "OK: $r"}
puts @@FXEND_924@@
