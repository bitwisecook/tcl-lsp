# fixture 939: A-store-outerread a::b->::::a::b
proc p_939 {} {; return}
p_939
if {[catch {set v $::::a::b} r]} {puts "ERR: $r"} else {puts "OK: $r"}
puts @@FXEND_939@@
