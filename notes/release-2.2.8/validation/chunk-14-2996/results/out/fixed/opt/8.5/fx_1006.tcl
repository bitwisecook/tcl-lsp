# fixture 1006: A-store-quotedread ::a:::b->::a:::b
proc p_1006 {} {set ::a:::b 3; if 1 "puts \$::a:::b"}
if {[catch {p_1006} r]} {puts "ERR: $r"} else {puts "OK: $r"}
puts @@FXEND_1006@@
