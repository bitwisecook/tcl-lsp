proc p_1003 {} {set ::a:::b 3;if 1 "puts \$::a::b"};if {[catch {p_1003} r]} {puts "ERR: $r"} else {puts "OK: $r"};puts @@FXEND_1003@@
