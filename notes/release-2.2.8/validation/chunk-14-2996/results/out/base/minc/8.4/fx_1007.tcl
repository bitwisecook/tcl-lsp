proc p_1007 {} {set ::a:::b 3;puts $::a:::b};if {[catch {p_1007} r]} {puts "ERR: $r"} else {puts "OK: $r"};puts @@FXEND_1007@@
