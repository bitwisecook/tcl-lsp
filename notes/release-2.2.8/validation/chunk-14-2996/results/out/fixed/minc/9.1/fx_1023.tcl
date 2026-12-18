proc p_1023 {} {set ::::a::b 3;return};p_1023;if {[catch {set v $::a::b} r]} {puts "ERR: $r"} else {puts "OK: $r"};puts @@FXEND_1023@@
