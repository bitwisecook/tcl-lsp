proc p_1018 {} {set ::::a::b 3;if 1 "puts \$a::::b"};if {[catch {p_1018} r]} {puts "ERR: $r"} else {puts "OK: $r"};puts @@FXEND_1018@@
