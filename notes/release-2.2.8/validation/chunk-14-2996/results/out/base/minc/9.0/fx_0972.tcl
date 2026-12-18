proc p_972 {} {set a::::b 3;return};p_972;if {[catch {set v $::a:::b} r]} {puts "ERR: $r"} else {puts "OK: $r"};puts @@FXEND_972@@
