# fixture 952: A-store-quotedread a:::b->::a:::b
proc p_952 {} {set a:::b 3; if 1 "puts \$::a:::b"}
if {[catch {p_952} r]} {puts "ERR: $r"} else {puts "OK: $r"}
puts @@FXEND_952@@
