# fixture 925: A-store-quotedread a::b->a:::b
proc p_925 {} {set a::b 3; if 1 "puts \$a:::b"}
if {[catch {p_925} r]} {puts "ERR: $r"} else {puts "OK: $r"}
puts @@FXEND_925@@
