proc p_1024 {} {set ::::a::b 3;if 1 "puts \$::a:::b"};if {[catch {p_1024} r]} {puts "ERR: $r"} else {puts "OK: $r"};puts @@FXEND_1024@@
