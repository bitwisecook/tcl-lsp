proc p_977 {} {set ::a::b 3;puts $a::b};if {[catch {p_977} r]} {puts "ERR: $r"} else {puts "OK: $r"};puts @@FXEND_977@@
