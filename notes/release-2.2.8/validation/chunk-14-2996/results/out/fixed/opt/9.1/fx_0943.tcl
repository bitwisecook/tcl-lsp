# fixture 943: A-store-quotedread a:::b->a:::b
proc p_943 {} {set a:::b 3; if 1 "puts \$a:::b"}
if {[catch {p_943} r]} {puts "ERR: $r"} else {puts "OK: $r"}
puts @@FXEND_943@@
