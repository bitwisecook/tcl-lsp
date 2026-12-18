proc p_980 {} {set ::a::b 3;puts $a:::b};if {[catch {p_980} r]} {puts "ERR: $r"} else {puts "OK: $r"};puts @@FXEND_980@@
