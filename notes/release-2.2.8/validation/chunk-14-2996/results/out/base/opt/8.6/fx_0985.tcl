# fixture 985: A-store-quotedread ::a::b->::a::b
proc p_985 {} {set ::a::b 3; if 1 "puts \$::a::b"}
if {[catch {p_985} r]} {puts "ERR: $r"} else {puts "OK: $r"}
puts @@FXEND_985@@
