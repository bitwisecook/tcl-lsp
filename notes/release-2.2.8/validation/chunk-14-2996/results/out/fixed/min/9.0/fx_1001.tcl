proc p_1001 {} {set ::a:::b 3;puts $a::::b};if {[catch {p_1001} r]} {puts "ERR: $r"} else {puts "OK: $r"};puts @@FXEND_1001@@
