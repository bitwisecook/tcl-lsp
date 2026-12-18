proc p_1028 {} {set ::::a::b 3;puts $::::a::b};if {[catch {p_1028} r]} {puts "ERR: $r"} else {puts "OK: $r"};puts @@FXEND_1028@@
