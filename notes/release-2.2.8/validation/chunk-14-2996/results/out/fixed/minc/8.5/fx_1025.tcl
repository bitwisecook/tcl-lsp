proc p_1025 {} {set ::::a::b 3;puts $::a:::b};if {[catch {p_1025} r]} {puts "ERR: $r"} else {puts "OK: $r"};puts @@FXEND_1025@@
