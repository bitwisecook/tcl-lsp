proc p_1005 {} {set ::a:::b 3;return};p_1005;if {[catch {set v $::a::b} r]} {puts "ERR: $r"} else {puts "OK: $r"};puts @@FXEND_1005@@
