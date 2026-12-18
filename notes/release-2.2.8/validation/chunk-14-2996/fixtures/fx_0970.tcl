# fixture 970: A-store-quotedread a::::b->::a:::b
proc p_970 {} {set a::::b 3; if 1 "puts \$::a:::b"}
if {[catch {p_970} r]} {puts "ERR: $r"} else {puts "OK: $r"}
puts @@FXEND_970@@
